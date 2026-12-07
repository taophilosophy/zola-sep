// 主题 i18n 契约校验（bun 运行）：
// 1. templates/**/*.html 中所有静态 i18n.<key> 引用必须同时存在于 zh.toml 与 en.toml；
// 2. zh/en 两份词典的键集必须一致；
// 3. 词典值不得含双引号、反斜杠或换行——head.html 会把提示块文案注入 CSS 字符串。
// 动态键 i18n["lang_" ~ code] 由运行时 | default(value=code) 兜底，不在此列。

import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const i18nDir = join(root, "static", "sep-i18n");

function parseFlatToml(path) {
  const text = readFileSync(path, "utf8");
  const entries = new Map();
  for (const line of text.split(/\r?\n/)) {
    const match = line.match(/^([A-Za-z0-9_]+)\s*=\s*"(.*)"\s*$/);
    if (match) entries.set(match[1], match[2]);
  }
  return entries;
}

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, out);
    else if (name.endsWith(".html")) out.push(path);
  }
  return out;
}

const zh = parseFlatToml(join(i18nDir, "zh.toml"));
const en = parseFlatToml(join(i18nDir, "en.toml"));
const errors = [];
const warnings = [];

for (const [name, table] of [
  ["zh.toml", zh],
  ["en.toml", en]
]) {
  for (const [key, value] of table) {
    if (/["\\\n\r]/.test(value)) {
      errors.push(`${name}: 键 ${key} 的值含双引号、反斜杠或换行，会破坏 CSS 变量注入`);
    }
  }
}

for (const key of zh.keys()) {
  if (!en.has(key)) errors.push(`zh.toml 有键 ${key}，en.toml 缺失`);
}
for (const key of en.keys()) {
  if (!zh.has(key)) errors.push(`en.toml 有键 ${key}，zh.toml 缺失`);
}

const used = new Set();
for (const file of walk(join(root, "templates"))) {
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(/i18n\.([A-Za-z_][A-Za-z0-9_]*)/g)) {
    used.add(match[1]);
    const rel = relative(root, file).replaceAll("\\", "/");
    if (!zh.has(match[1])) errors.push(`${rel}: 引用 i18n.${match[1]}，zh.toml 缺失`);
    if (!en.has(match[1])) errors.push(`${rel}: 引用 i18n.${match[1]}，en.toml 缺失`);
  }
}

for (const key of zh.keys()) {
  if (!used.has(key)) warnings.push(`键 ${key} 未被模板直接引用（可能是动态键或预留文案）`);
}

if (warnings.length) {
  for (const warning of warnings) console.warn(`warn: ${warning}`);
}
if (errors.length) {
  for (const error of errors) console.error(`error: ${error}`);
  console.error(`\ni18n 校验失败：${errors.length} 项`);
  process.exit(1);
}
console.log(`i18n 校验通过：${zh.size} 个键，模板引用 ${used.size} 个`);

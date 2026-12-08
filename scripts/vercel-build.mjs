// Vercel 构建步骤：调用安装阶段下载的 ./zola 构建主题演示站。
// base_url 优先取 ZOLA_BASE_URL；否则用 Vercel 的生产域名/部署域名，
// 避免把 zola.toml 里的 GitHub Pages 地址带进 Vercel 产物。
import { execFileSync } from "node:child_process";

function ipv4IsPrivate(value) {
  const parts = value.split(".");
  if (parts.length !== 4) return null;
  const octets = parts.map(Number);
  if (octets.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) return null;
  const [a, b] = octets;
  if (a === 0 || a === 10 || a === 127) return true;
  if (a === 169 && b === 254) return true;
  if (a === 192 && b === 168) return true;
  if (a === 172 && b >= 16 && b <= 31) return true;
  return false;
}

function mappedIpv4(hex) {
  const parts = hex.split(":");
  if (parts.length !== 2) return null;
  const hi = Number.parseInt(parts[0], 16);
  const lo = Number.parseInt(parts[1], 16);
  if (Number.isNaN(hi) || Number.isNaN(lo)) return null;
  return `${hi >> 8}.${hi & 255}.${lo >> 8}.${lo & 255}`;
}

function privateHost(hostname) {
  let host = hostname.toLowerCase();
  // WHATWG URL 的 IPv6 hostname 带方括号；尾点表示绝对域名，归一后再判定。
  if (host.startsWith("[") && host.endsWith("]")) host = host.slice(1, -1);
  if (host.endsWith(".")) host = host.slice(0, -1);
  if (host === "localhost" || host.endsWith(".localhost")) return true;
  if (host === "::" || host === "::1") return true;
  // IPv4-mapped IPv6（::ffff:127.0.0.1 在 URL 中会归一成 ::ffff:7f00:1）
  const mapped = host.match(/^::ffff:(.+)$/);
  if (mapped) {
    const v4 = mappedIpv4(mapped[1]);
    if (v4) return ipv4IsPrivate(v4) === true;
  }
  const v4 = ipv4IsPrivate(host);
  if (v4 !== null) return v4;
  // IPv6 ULA fc00::/7 与 link-local fe80::/10
  if (/^f[cd][0-9a-f]{2}:/.test(host)) return true;
  if (/^fe[89ab][0-9a-f]:/.test(host)) return true;
  return false;
}

function baseUrl() {
  const explicit = process.env.ZOLA_BASE_URL;
  if (explicit) return explicit;
  const host = process.env.VERCEL_PROJECT_PRODUCTION_URL || process.env.VERCEL_URL;
  return host ? `https://${host}/` : "";
}

const args = ["build"];
const base = baseUrl();
if (base) {
  const url = new URL(base);
  if (url.protocol !== "https:") throw new Error(`non-https base URL: ${base}`);
  if (privateHost(url.hostname)) throw new Error(`private base URL: ${url.hostname}`);
  args.push("--base-url", url.href);
}

const binary = process.env.ZOLA_BIN || "./zola";
execFileSync(binary, args, { stdio: "inherit" });

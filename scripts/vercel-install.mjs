// Vercel 安装步骤：下载官方 Zola musl 静态二进制到仓库根（./zola）。
// 固定 ZOLA_VERSION（默认 0.23.6），只允许 https 与 GitHub 发布域名；
// 下载后按版本内置的 SHA-256 校验，再解压并校验二进制可执行。
// Vercel 的 glibc 镜像不适合较新 Zola，故用 musl 构建。
import { chmod, mkdtemp, rm } from "node:fs/promises";
import { createReadStream, createWriteStream } from "node:fs";
import { createHash } from "node:crypto";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { execFileSync } from "node:child_process";
import { pipeline } from "node:stream/promises";
import { Readable } from "node:stream";

const VERSION = process.env.ZOLA_VERSION || "0.23.6";
if (!/^\d+\.\d+\.\d+$/.test(VERSION)) {
  throw new Error(`Invalid ZOLA_VERSION: ${VERSION}`);
}

// 上游 release 资产带 Sigstore 签名（gh attestation verify --owner getzola <artifact>）；
// 这里按版本内置 musl x86_64 资产的 SHA-256，作为构建期可离线复算的等价校验。
// 新版本必须先在 PINS 登记哈希，或用 ZOLA_SHA256 显式提供，否则拒绝安装。
const PINS = {
  "0.23.6": "7d77a4220a4f699cba2fc0e0c7859f780e887e269159ad4fab90e11ea16c906f",
};

const ALLOWED_HOSTS = new Set([
  "github.com",
  "objects.githubusercontent.com",
  "release-assets.githubusercontent.com",
]);

function checkedUrl(raw) {
  const url = new URL(raw);
  if (url.protocol !== "https:") throw new Error(`non-https URL: ${raw}`);
  if (!ALLOWED_HOSTS.has(url.hostname)) throw new Error(`host not allowed: ${url.hostname}`);
  return url;
}

const asset = `zola-v${VERSION}-x86_64-unknown-linux-musl.tar.gz`;
const url = checkedUrl(
  `https://github.com/getzola/zola/releases/download/v${VERSION}/${asset}`
);

const expectedSha256 = (process.env.ZOLA_SHA256 || PINS[VERSION] || "").toLowerCase();
if (!/^[0-9a-f]{64}$/.test(expectedSha256)) {
  throw new Error(`Missing SHA-256 pin for Zola ${VERSION}; set ZOLA_SHA256`);
}

function sha256File(path) {
  return new Promise((resolve, reject) => {
    const hash = createHash("sha256");
    const stream = createReadStream(path);
    stream.on("error", reject);
    stream.on("data", (chunk) => hash.update(chunk));
    stream.on("end", () => resolve(hash.digest("hex")));
  });
}

const response = await fetch(url, {
  redirect: "follow",
  headers: { "user-agent": "zola-sep vercel install" },
  signal: AbortSignal.timeout(120000),
});
checkedUrl(response.url);
if (!response.ok || !response.body) {
  throw new Error(`Failed to download Zola: HTTP ${response.status}`);
}
const size = Number(response.headers.get("content-length") || 0);
if (size > 100 * 1024 * 1024) {
  throw new Error(`Zola archive too large: ${size} bytes`);
}

const temp = await mkdtemp(join(tmpdir(), "zola-sep-"));
try {
  const archive = join(temp, asset);
  await pipeline(Readable.fromWeb(response.body), createWriteStream(archive));
  const actualSha256 = await sha256File(archive);
  if (actualSha256 !== expectedSha256) {
    throw new Error(
      `SHA-256 mismatch for ${asset}: expected ${expectedSha256}, got ${actualSha256}`
    );
  }
  execFileSync("tar", ["-xzf", archive, "-C", process.cwd()], { stdio: "inherit" });
  const binary = join(process.cwd(), "zola");
  await chmod(binary, 0o755);
  const version = execFileSync(binary, ["--version"], { encoding: "utf8" }).trim();
  if (!version.includes(VERSION)) {
    throw new Error(`Unexpected Zola version: ${version}`);
  }
  console.log(version);
} finally {
  await rm(temp, { recursive: true, force: true });
}

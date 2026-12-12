import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createWriteStream } from "node:fs";
import { access, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import https from "node:https";
import process from "node:process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const lockPath = join(root, "src-tauri", "mingit.lock.json");
const bundle = join(root, "src-tauri", ".bundle");
const dest = join(bundle, "mingit");
const marker = join(dest, "cmd", "git.exe");

async function main() {
  if (process.arch !== "x64") {
    throw new Error("安装包只带 64 位 MinGit。");
  }
  const lock = JSON.parse(await readFile(lockPath, "utf8"));
  const stampPath = join(bundle, "mingit.sha256");
  const have = await readFile(stampPath, "utf8").catch(() => "");
  if (have.trim() === lock.sha256) {
    try {
      await access(marker);
      return;
    } catch {
      await rm(dest, { recursive: true, force: true });
    }
  }
  await mkdir(bundle, { recursive: true });
  const zip = join(bundle, lock.file);
  await download(lock.url, zip);
  const digest = createHash("sha256").update(await readFile(zip)).digest("hex");
  if (digest !== lock.sha256) {
    throw new Error(`MinGit 校验失败 ${digest}`);
  }
  await rm(dest, { recursive: true, force: true });
  await mkdir(dest, { recursive: true });
  extract(zip, dest);
  await access(marker);
  await writeFile(stampPath, `${lock.sha256}\n`);
  await rm(zip, { force: true });
}

function extract(zip, destDir) {
  const code = [
    "import pathlib, sys, zipfile",
    "root = pathlib.Path(sys.argv[2]).resolve()",
    "with zipfile.ZipFile(sys.argv[1]) as packed:",
    "    for info in packed.infolist():",
    "        target = (root / info.filename).resolve()",
    "        if target != root and root not in target.parents:",
    "            raise SystemExit('MinGit 压缩包路径不安全')",
    "    packed.extractall(root)",
    "marker = root / 'cmd' / 'git.exe'",
    "if not marker.is_file():",
    "    raise SystemExit('MinGit 里没有 cmd/git.exe')",
  ].join("\n");
  const pythons = process.platform === "win32" ? ["python", "py", "python3"] : ["python3", "python"];
  let status = 1;
  for (const bin of pythons) {
    const result = spawnSync(bin, ["-c", code, zip, destDir], { stdio: "inherit" });
    if (result.error && result.error.code === "ENOENT") {
      continue;
    }
    status = result.status ?? 1;
    if (status === 0) {
      return;
    }
    break;
  }
  process.exit(status);
}

function download(url, destFile) {
  return new Promise((resolve, reject) => {
    const file = createWriteStream(destFile);
    const fail = (error) => {
      file.close(() => reject(error));
    };
    const go = (next, left) => {
      if (left < 0) {
        fail(new Error("下载 MinGit 重定向过多"));
        return;
      }
      const req = https.get(next, { headers: { "user-agent": "odgit-mingit" } }, (res) => {
        const code = res.statusCode ?? 0;
        if (code >= 300 && code < 400 && res.headers.location) {
          res.resume();
          go(new URL(res.headers.location, next).toString(), left - 1);
          return;
        }
        if (code !== 200) {
          res.resume();
          fail(new Error(`下载 MinGit 失败 ${code}`));
          return;
        }
        res.pipe(file);
        file.on("finish", () => file.close(() => resolve()));
        res.on("error", fail);
      });
      req.on("error", fail);
    };
    go(url, 5);
  });
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : err);
  process.exit(1);
});

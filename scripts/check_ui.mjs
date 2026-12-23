// 画面（ui/ と mobile/ui/）の JavaScript と CSS の読み込みを確かめる。Node だけで動く（ほかに何も入れなくてよい）。
//   node scripts/check_ui.mjs
// 確かめること：
//  1. 文法の誤り（node --check）
//  2. index.html が読み込むファイル（.js・.css）があるか。読み込まれていない .js・.css がないか
//  3. 同じページで読み込むファイルどうしで、いちばん外側の名前（const・let・function など）が重なっていないか。
//     const・let が重なると、あとのファイルが読み込みで止まる。function が重なると、あとのものが黙って上書きする
//  4. ui/ が元の写し（aozora.js・conflict.js・annot_core.js・lines.js・common.js・frames_core.js・aozora.css）が、mobile/ui/ の写しと同じか（違っても、ビルドの前に写し直される）
// 誤りがあれば最後に知らせて、終わりのコードを 1 にする。

import { readFileSync, readdirSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const PAGES = ["ui", "mobile/ui"];
const COPIES = ["aozora.js", "conflict.js", "annot_core.js", "lines.js", "common.js", "frames_core.js", "aozora.css"]; // ui/ が元で、mobile/ui/ へ写すもの（mobile の tauri.conf.json）

const errors = [];
const notes = [];

/** index.html の <link rel="stylesheet" href="…"> */
function stylesOf(dir) {
  const html = readFileSync(join(ROOT, dir, "index.html"), "utf8");
  return [...html.matchAll(/<link\b[^>]*\brel="stylesheet"[^>]*\bhref="([^"]+)"/g)].map((m) => m[1]).filter((s) => !/^https?:/.test(s));
}

/** index.html の <script src="…"> を、読み込む順に */
function scriptsOf(dir) {
  const html = readFileSync(join(ROOT, dir, "index.html"), "utf8");
  return [...html.matchAll(/<script\b[^>]*\bsrc="([^"]+)"/g)].map((m) => m[1]).filter((s) => !/^https?:/.test(s));
}

/** いちばん外側（行の頭から書いたもの）で決めている名前 → { 名前: 種類 } */
function topNames(src) {
  const out = new Map();
  for (const line of src.split("\n")) {
    let m = line.match(/^(?:async\s+)?function\s*\*?\s*([A-Za-z_$][\w$]*)/);
    if (m) {
      out.set(m[1], "function");
      continue;
    }
    m = line.match(/^class\s+([A-Za-z_$][\w$]*)/);
    if (m) {
      out.set(m[1], "class");
      continue;
    }
    m = line.match(/^(const|let|var)\s+([A-Za-z_$][\w$]*)/);
    if (m) {
      out.set(m[2], m[1]);
      continue;
    }
    // const { invoke } = … のような分けて受け取る形
    m = line.match(/^(const|let|var)\s*\{([^}]*)\}/);
    if (m) {
      for (const part of m[2].split(",")) {
        const name = part.split(":").pop().split("=")[0].trim();
        if (name) out.set(name, m[1]);
      }
    }
  }
  return out;
}

for (const dir of PAGES) {
  const scripts = scriptsOf(dir);
  const styles = stylesOf(dir);
  const files = readdirSync(join(ROOT, dir)).filter((f) => f.endsWith(".js"));
  const cssFiles = readdirSync(join(ROOT, dir)).filter((f) => f.endsWith(".css"));

  // 2. 読み込むファイルがあるか・読み込まれていないファイル
  for (const s of [...scripts, ...styles]) {
    if (existsSync(join(ROOT, dir, s))) continue;
    if (dir !== "ui" && COPIES.includes(s)) notes.push(`${dir}/${s} はまだ写していません（ビルドの前に ui/ から写ります）`);
    else errors.push(`${dir}/index.html が読み込む ${s} がありません`);
  }
  for (const f of files) if (!scripts.includes(f)) errors.push(`${dir}/${f} は index.html で読み込まれていません`);
  for (const f of cssFiles) if (!styles.includes(f)) errors.push(`${dir}/${f} は index.html で読み込まれていません`);

  // 1. 文法
  const present = scripts.filter((s) => existsSync(join(ROOT, dir, s)));
  for (const s of present) {
    const r = spawnSync(process.execPath, ["--check", join(ROOT, dir, s)], { encoding: "utf8" });
    if (r.status !== 0) errors.push(`${dir}/${s} の文法：\n${(r.stderr || "").trim()}`);
  }

  // 3. 名前の重なり（読み込む順に見て、前のファイルで決めた名前と重なれば知らせる）
  const seen = new Map(); // 名前 → [ファイル, 種類]
  for (const s of present) {
    for (const [name, kind] of topNames(readFileSync(join(ROOT, dir, s), "utf8"))) {
      const prev = seen.get(name);
      if (prev) {
        const stop = kind !== "function" || prev[1] !== "function";
        errors.push(
          `${dir}：${name} が ${prev[0]}（${prev[1]}）と ${s}（${kind}）の両方にあります` +
            (stop ? "（読み込みで止まります）" : "（あとのものが上書きします）")
        );
      } else seen.set(name, [s, kind]);
    }
  }
}

// 4. 写しが元と同じか
for (const f of COPIES) {
  const a = join(ROOT, "ui", f);
  const b = join(ROOT, "mobile/ui", f);
  if (existsSync(b) && readFileSync(a, "utf8") !== readFileSync(b, "utf8")) {
    notes.push(`mobile/ui/${f} が ui/${f} と違います（古い写し。ビルドの前に写し直されます。直すのは ui/ の側）`);
  }
}

const count = PAGES.map((d) => `${d} ${scriptsOf(d).length}個`).join("・");
for (const n of notes) console.log("注意：" + n);
if (errors.length) {
  for (const e of errors) console.log("誤り：" + e);
  console.log(`\n${errors.length}件の誤りがあります（${count}）`);
  process.exit(1);
}
console.log(`問題ありません（${count}のファイルを確かめました）`);

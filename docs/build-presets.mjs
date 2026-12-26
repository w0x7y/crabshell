// Writes the gallery in site/desktops.html, a page for each desktop in
// site/desktops/ and their sitemap entries, all from desktops/presets.json.
// build-search.mjs runs it first, so one command updates the whole site:
//
//   node docs/build-search.mjs
//
// It exits with 1 and names each preset whose entry, directory, screenshot or
// Crabshell version doesn't fit.
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const docs = dirname(fileURLToPath(import.meta.url));
const desktops = join(docs, "../desktops");
const site = join(docs, "site");
const REPO = "https://github.com/w0x7y/crabshell";
const COMPOSITORS = { hyprland: "Hyprland", sway: "Sway", niri: "niri" };
const TEXTS = ["name", "min_cli", "summary", "about", "alt", "renderer"];
const METRICS = ["rss_mib", "first_frame_ms", "wakeups_per_minute"];
const NAME = /^[a-z0-9][a-z0-9-]*$/;
const VERSION = /^\d+\.\d+(?:\.\d+)?$/;
const COMMIT = /^[0-9a-f]{40}([0-9a-f]{24})?$/;

const { measured, presets } = JSON.parse(
  readFileSync(join(desktops, "presets.json"), "utf8"),
);

const problems = [];
const isText = (value) => typeof value === "string" && value.trim() !== "";
const noControl = (value) =>
  [...value].every((ch) => {
    const code = ch.charCodeAt(0);
    return code >= 0x20 && code !== 0x7f;
  });
const validRepo = (value) => {
  if (
    typeof value !== "string" ||
    value.length > 512 ||
    !noControl(value) ||
    /[\s?#\\]/.test(value) ||
    !value.startsWith("https://") ||
    value.endsWith("/")
  ) {
    return false;
  }
  const rest = value.slice("https://".length);
  const slash = rest.indexOf("/");
  if (slash <= 0) return false;
  const host = rest.slice(0, slash);
  const path = rest.slice(slash + 1);
  return (
    !host.includes("@") &&
    !host.startsWith("-") &&
    !host.startsWith(".") &&
    host.includes(".") &&
    path.split("/").some((segment) => segment !== "")
  );
};
const validSubdir = (value) => {
  if (
    typeof value !== "string" ||
    value.length === 0 ||
    value.length > 256 ||
    !noControl(value) ||
    value.startsWith("-") ||
    value.startsWith("/") ||
    value.endsWith("/") ||
    value.includes("\\")
  ) {
    return false;
  }
  return value
    .split("/")
    .every(
      (part) => part !== "" && part !== "." && part !== ".." && part !== ".git",
    );
};
for (const key of ["crabshell", "date", "on"]) {
  if (!isText(measured?.[key])) problems.push(`measured: ${key} is missing`);
}
const folders = readdirSync(desktops, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name);
const names = presets.map((preset) => preset.name);
for (const folder of folders.filter((folder) => !names.includes(folder))) {
  problems.push(`desktops/${folder} has no entry in presets.json`);
}
presets.forEach((preset, at) => {
  const { name } = preset;
  const wrong = (what) =>
    problems.push(`${name ?? `entry ${at + 1}`}: ${what}`);
  for (const key of [...TEXTS, "needs"]) {
    if (!isText(preset[key])) wrong(`${key} is missing`);
  }
  if (isText(name) && !NAME.test(name)) {
    wrong("name must use lowercase letters, digits and hyphens");
  }
  if (isText(preset.min_cli) && !VERSION.test(preset.min_cli)) {
    wrong("min_cli must look like major.minor or major.minor.patch");
  }
  for (const key of ["compositors", "tags"]) {
    if (!preset[key]?.length || !preset[key].every?.(isText)) {
      wrong(`${key} needs a list of names`);
    }
  }
  for (const key of METRICS) {
    if (
      preset[key] !== null &&
      !(Number.isFinite(preset[key]) && preset[key] >= 0)
    ) {
      wrong(`${key} needs a number, or null before it is measured`);
    }
  }
  for (const id of preset.compositors ?? []) {
    if (!COMPOSITORS[id]) wrong(`${id} isn't a known compositor`);
  }
  if (names.indexOf(name) !== at) wrong("listed twice");
  if (!existsSync(join(docs, `site/img/desktop-${name}.jpg`))) {
    wrong(`docs/site/img/desktop-${name}.jpg is missing`);
  }
  if (
    preset.author !== undefined &&
    preset.author !== null &&
    (!isText(preset.author) ||
      preset.author.length > 100 ||
      !noControl(preset.author))
  ) {
    wrong("author must be plain non-empty text");
  }
  const hasRepo = preset.repo !== undefined && preset.repo !== null;
  if (hasRepo) {
    if (folders.includes(name)) {
      wrong(`cannot set repo while desktops/${name}/ also exists`);
    }
    if (!validRepo(preset.repo)) {
      wrong("repo must be an https:// repository URL without a trailing slash");
    }
    if (typeof preset.commit !== "string" || !COMMIT.test(preset.commit)) {
      wrong("commit must be a 40- or 64-character lowercase hex SHA");
    }
    if (!isText(preset.author)) {
      wrong("community preset needs author");
    }
    if (
      preset.subdir !== undefined &&
      preset.subdir !== null &&
      !validSubdir(preset.subdir)
    ) {
      wrong("subdir must be a safe relative path");
    }
    return;
  }
  if (preset.commit !== undefined && preset.commit !== null) {
    wrong("commit needs repo");
  }
  if (preset.subdir !== undefined && preset.subdir !== null) {
    wrong("subdir needs repo");
  }
  if (!folders.includes(name)) return wrong(`desktops/${name}/ is missing`);
  const manifest = join(desktops, name, "Cargo.toml");
  const major =
    existsSync(manifest) &&
    readFileSync(manifest, "utf8").match(
      /^crabshell\s*=\s*(?:\{[^}]*?\bversion\s*=\s*)?"\D*(\d+)/m,
    )?.[1];
  if (!major) {
    wrong("Cargo.toml names no crabshell version");
  } else if (!(Number(major) <= parseInt(preset.min_cli, 10))) {
    wrong(`builds on Crabshell ${major}, but min_cli is ${preset.min_cli}`);
  }
});
if (problems.length) {
  for (const problem of problems) console.error(`presets.json: ${problem}`);
  process.exit(1);
}

const esc = (text) =>
  text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
const image = (preset, root) =>
  `src="${root}img/desktop-${esc(preset.name)}.jpg" width="960" height="540"`;
const compositors = (preset) =>
  preset.compositors.map((id) => COMPOSITORS[id]).join(", ");
const tags = (preset) =>
  preset.tags.map((tag) => tag.replace(/-/g, " ")).join(", ");

const card = (preset, at) => {
  const { name, summary, about, needs, renderer, author } = preset;
  const find = [summary, about, needs, renderer, author, ...preset.tags]
    .filter(Boolean)
    .join(" ");
  return `
          <a class="desktop" id="${esc(name)}" href="desktops/${esc(name)}.html" data-find="${esc(find)}">
            <img ${image(preset, "")} alt=""${at > 7 ? ' loading="lazy"' : ""} />
            <strong>${esc(name)}</strong>
            <span>${compositors(preset)}</span>
          </a>`;
};

const pager = (preset, side, label) =>
  preset
    ? `
          <a class="${side}" href="${esc(preset.name)}.html"><span>${label}</span>${esc(preset.name)}</a>`
    : "";

const theme = (preset, at) => {
  const name = esc(preset.name);
  const memory =
    preset.rss_mib === null
      ? "Memory not measured yet"
      : `<b>${preset.rss_mib.toFixed(1)} MiB</b> idle RAM, ${esc(measured.on)}`;
  const authorRow = preset.author
    ? `\n              <dt>Author</dt>\n              <dd>${esc(preset.author)}</dd>`
    : "";
  const commitRow = preset.repo
    ? `\n              <dt>Commit</dt>\n              <dd><code>${esc(preset.commit.slice(0, 12))}</code></dd>`
    : "";
  const manual = preset.repo
    ? `$ git clone ${esc(preset.repo)} ${name}
$ git -C ${name} checkout ${esc(preset.commit)}
$ crabshell use ${name}${preset.subdir ? `/${esc(preset.subdir)}` : ""}`
    : `$ git clone --depth 1 ${REPO}
$ crabshell use crabshell/desktops/${name}`;
  const repoClean = preset.repo ? preset.repo.replace(/\.git$/, "") : "";
  const sourceUrl = preset.repo
    ? repoClean.startsWith("https://github.com/")
      ? `${repoClean}/tree/${preset.commit}${preset.subdir ? `/${preset.subdir}` : ""}`
      : preset.repo
    : `${REPO}/tree/main/desktops/${preset.name}`;
  const note = preset.repo
    ? `Community preset from an external repository. Inspect its source before switching, and <a href="../desktops.html#use-one">check unlocking before you switch</a> if it locks on suspend.`
    : `It locks the screen on suspend. <a href="../desktops.html#use-one">Check unlocking before you switch</a>.`;
  const sourceLabel = preset.repo
    ? "Source and setup notes"
    : "Source and setup notes on GitHub";
  return `<!doctype html>
<!-- Made by build-presets.mjs. Don't edit it by hand. -->
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>${name} | Crabshell</title>
    <!-- prettier-ignore -->
    <meta name="description" content="${esc(preset.about)}" />
    <script>
      try {
        var t = localStorage.getItem("crabshell:theme");
        if (t === "light" || t === "dark")
          document.documentElement.dataset.theme = t;
      } catch (e) {}
    </script>
    <link rel="icon" href="../logo.svg" type="image/svg+xml" />
    <link rel="stylesheet" href="../site.css" />
    <script src="../site.js" defer></script>
  </head>
  <body class="wide">
    <header class="bar">
      <a class="brand" href="../index.html"
        ><img src="../logo.svg" alt="" width="20" height="20" />crabshell</a
      >
      <a class="ws" href="../desktops.html">Desktops</a>
      <a class="ws" href="../docs/index.html">Docs</a>
    </header>
    <!-- prettier-ignore -->
    <main>
      <div class="theme wrap">
        <p class="theme-back"><a href="../desktops.html">All desktops</a></p>
        <h1>${name}</h1>
        <div class="theme-body">
          <img ${image(preset, "../")} alt="${esc(preset.alt)}" />
          <div>
            <p class="theme-about">${esc(preset.about)}</p>
            <p class="theme-memory">${memory}</p>
            <dl>
              <dt>Runs on</dt>
              <dd>${compositors(preset)}</dd>${authorRow}
              <dt>Needs</dt>
              <dd>${esc(preset.needs)}</dd>
              <dt>Renderer</dt>
              <dd>${esc(preset.renderer)}</dd>
              <dt>Version</dt>
              <dd>Crabshell ${esc(preset.min_cli)} or later</dd>${commitRow}
              <dt>Tags</dt>
              <dd>${esc(tags(preset))}</dd>
            </dl>
            <pre data-file="Crabshell 1.5 or later"><code class="sh">$ crabshell install ${name}</code></pre>
            <pre data-file="Download without switching"><code class="sh">$ crabshell install ${name} --to ~/${name}</code></pre>
            <pre data-file="Crabshell 1.4"><code class="sh">${manual}</code></pre>
            <p>${note}</p>
            <p><a href="${esc(sourceUrl)}">${sourceLabel}</a></p>
          </div>
        </div>
        <nav class="pager" aria-label="Previous and next desktop">${pager(presets[at - 1], "prev", "Previous")}${pager(presets[at + 1], "next", "Next")}
        </nav>
      </div>
    </main>
  </body>
</html>
`;
};

const START = "<!-- presets: made by build-presets.mjs, don't edit by hand -->";
const END = "<!-- /presets -->";
const fill = (file, text) => {
  const old = readFileSync(join(site, file), "utf8");
  const from = old.indexOf(START);
  const to = old.indexOf(END);
  if (from < 0 || to < from) {
    console.error(`${file}: the markers for the presets are missing`);
    process.exit(1);
  }
  writeFileSync(
    join(site, file),
    old.slice(0, from + START.length) + text + old.slice(to),
  );
};
fill(
  "desktops.html",
  `
        <!-- prettier-ignore -->
        <div class="desktops">${presets.map(card).join("")}
        </div>
        `,
);
fill(
  "sitemap.xml",
  `${names
    .map(
      (name) => `
  <url>
    <loc>https://w0x7y.dev/crabshell/desktops/${esc(name)}.html</loc>
  </url>`,
    )
    .join("")}
  `,
);
// Every page in it is made here, so one for a removed desktop goes too.
rmSync(join(site, "desktops"), { recursive: true, force: true });
mkdirSync(join(site, "desktops"));
presets.forEach((preset, at) =>
  writeFileSync(
    join(site, "desktops", `${preset.name}.html`),
    theme(preset, at),
  ),
);
console.log(`desktops: ${presets.length} pages`);

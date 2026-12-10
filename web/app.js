// Andurnsprāk translator front end. All translation happens in the WebAssembly
// module built from crates/andur-web; this file only draws the page.
import init, { translate, gloss, wordbook } from "./pkg/andur_web.js";

const REPO = "https://github.com/ParrotsAreGreat/andurnsprak";
const $ = (id) => document.getElementById(id);
const src = $("src"), out = $("out"), status = $("status"), flags = $("flags");
let toAndouran = true;
let ready = false;
let lastInput = "";

const KIND_LABEL = {
  provisional: "provisional grammar",
  proposed: "proposed word",
  derived: "built from known words",
  generated: "generated",
  loan: "German loan",
  unknown: "no translation yet",
  name: "name",
  maybename: "name? (not in the dictionary)",
};

function esc(s) {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

// ── Translate ─────────────────────────────────────────────────────────────

function run() {
  if (!ready) return;
  const text = src.value.trim();
  lastInput = text;
  $("count").textContent = `${src.value.length} characters`;
  flags.innerHTML = "";
  if (!text) {
    out.innerHTML = `<span class="empty">${toAndouran ? "The Andouran translation appears here." : "The meaning appears here."}</span>`;
    status.textContent = "Ready";
    return;
  }
  if (toAndouran) showTranslation(JSON.parse(translate(text, $("nomacrons").checked)));
  else showGloss(JSON.parse(gloss(text)));
}

let pieces = [];
function showTranslation(t) {
  pieces = t.pieces;
  let html = "";
  t.pieces.forEach((p, i) => {
    if (html && !p.glue) html += " ";
    const flagged = !["canon", "name", "punct"].includes(p.kind);
    html += flagged
      ? `<span class="w flag ${p.kind}" data-i="${i}" tabindex="0" title="${esc(KIND_LABEL[p.kind] || p.kind)}">${esc(p.text)}</span>`
      : `<span class="w">${esc(p.text)}</span>`;
  });
  out.innerHTML = html;
  const n = t.pieces.filter((p) => !["canon", "name", "punct"].includes(p.kind)).length;
  status.textContent = n ? `${n} flagged word${n > 1 ? "s" : ""}` : "All canon";
}

function showGloss(g) {
  let rows = g.words
    .filter((w) => !w.punct)
    .map((w) => {
      const tag = w.tag ? ` <span class="tag">(${esc(w.tag)})</span>` : "";
      const alt = w.alternatives.length ? ` <span class="tag">or ${esc(w.alternatives.join(", "))}</span>` : "";
      const cls = ["canon", "name"].includes(w.kind) ? "" : `w flag ${w.kind}`;
      return `<tr><td><span class="${cls}">${esc(w.an)}</span></td><td>${esc(w.en)}${tag}${alt}</td></tr>`;
    })
    .join("");
  out.innerHTML = `<div class="readable">${esc(g.readable)}</div><table class="glosstable">${rows}</table>`;
  const unknown = g.words.filter((w) => w.kind === "unknown").length;
  status.textContent = unknown ? `${unknown} word${unknown > 1 ? "s" : ""} not recognised` : "Gloss";
}

function setMode(andouran) {
  toAndouran = andouran;
  $("from").textContent = andouran ? "English" : "Andurnsprāk";
  $("to").textContent = andouran ? "Andurnsprāk" : "English (meaning)";
  src.placeholder = andouran ? "Write in English…" : "Write in Andouran… (macrons optional)";
  $("nomacrons").parentElement.hidden = !andouran;
  run();
}

$("mode").onclick = () => {
  // Swap: put the current output in the input, like most translators do.
  const outText = toAndouran ? pieces.map((p, i) => (i && !p.glue ? " " : "") + p.text).join("") : "";
  setMode(!toAndouran);
  if (outText && !toAndouran) {
    src.value = outText;
    run();
  }
};
$("nomacrons").onchange = run;
let timer;
src.addEventListener("input", () => {
  clearTimeout(timer);
  timer = setTimeout(run, 120);
});
$("clear").onclick = () => {
  src.value = "";
  run();
  src.focus();
};
$("copy").onclick = async () => {
  const text = toAndouran ? out.innerText : out.querySelector(".readable")?.innerText || "";
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text.trim());
    status.textContent = "Copied";
  } catch {
    status.textContent = "Couldn't copy";
  }
};
document.querySelectorAll(".chip").forEach((c) => {
  c.onclick = () => {
    if (c.dataset.en) setMode(true);
    if (c.dataset.an) setMode(false);
    src.value = c.dataset.en || c.dataset.an;
    run();
  };
});

// ── Word popover & suggestions ────────────────────────────────────────────

const pop = $("pop");
let suggestion = "";

function openPop(el) {
  const p = pieces[+el.dataset.i];
  if (!p) return;
  $("popword").textContent = p.text;
  $("popkind").textContent = KIND_LABEL[p.kind] || p.kind;
  $("popsrc").textContent = `From English: ${p.source}`;
  $("popnotes").innerHTML = p.notes.map((n) => `<li>${esc(n)}</li>`).join("");

  suggestion = [
    `**English word:** ${p.source}`,
    `**Translator's form:** ${p.text} (${KIND_LABEL[p.kind] || p.kind})`,
    `**Why it's flagged:** ${p.notes.join(" ")}`,
    `**Sentence:** ${lastInput}`,
    ``,
    `**My suggestion (optional):** `,
  ].join("\n");
  const title = `Word suggestion: ${p.source} → ${p.text}`;
  $("suggest").href = `${REPO}/issues/new?title=${encodeURIComponent(title)}&body=${encodeURIComponent(suggestion)}`;

  pop.hidden = false;
  const r = el.getBoundingClientRect();
  const left = Math.min(window.scrollX + r.left, window.scrollX + document.documentElement.clientWidth - pop.offsetWidth - 12);
  pop.style.left = `${Math.max(12, left)}px`;
  pop.style.top = `${window.scrollY + r.bottom + 8}px`;
}

out.addEventListener("click", (e) => {
  const el = e.target.closest(".w.flag[data-i]");
  if (el) {
    e.stopPropagation();
    openPop(el);
  }
});
out.addEventListener("keydown", (e) => {
  const el = e.target.closest(".w.flag[data-i]");
  if (el && (e.key === "Enter" || e.key === " ")) {
    e.preventDefault();
    openPop(el);
  }
});
$("popclose").onclick = () => (pop.hidden = true);
document.addEventListener("click", (e) => {
  if (!pop.contains(e.target)) pop.hidden = true;
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") pop.hidden = true;
});
$("suggestcopy").onclick = async () => {
  try {
    await navigator.clipboard.writeText(suggestion);
    $("suggestcopy").textContent = "Copied, send it to us on Discord";
    setTimeout(() => ($("suggestcopy").textContent = "Copy suggestion"), 2500);
  } catch {}
};

// ── Wordbook ──────────────────────────────────────────────────────────────

let words = [];
function drawWordbook() {
  const q = $("wbsearch").value.trim().toLowerCase();
  const fold = (s) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
  const fq = fold(q);
  const kind = $("wbkind").value;
  const hits = words.filter(
    (w) =>
      (!kind || w.kind === kind) &&
      (!q || w.en.includes(q) || fold(w.an).includes(fq) || w.variants.some((v) => fold(v).includes(fq))),
  );
  $("wbcount").textContent = `${hits.length} of ${words.length} words`;
  $("wordbook").innerHTML = hits
    .slice(0, 400)
    .map(
      (w) => `<div class="entry ${w.kind}">
        <div class="an">${esc(w.an)}</div>
        <div class="en">${esc(w.en)} <span class="muted">· ${esc(w.pos)}</span></div>
        <div class="meta">${esc(w.kind)}${w.variants.length ? " · also " + esc(w.variants.join(", ")) : ""}${w.note ? " · " + esc(w.note) : ""}</div>
      </div>`,
    )
    .join("");
}
$("wbsearch").addEventListener("input", drawWordbook);
$("wbkind").addEventListener("change", drawWordbook);

// ── Tabs ──────────────────────────────────────────────────────────────────

document.querySelectorAll(".tab").forEach((t) => {
  t.onclick = () => {
    document.querySelectorAll(".tab").forEach((x) => {
      x.classList.toggle("active", x === t);
      x.setAttribute("aria-selected", x === t);
    });
    document.querySelectorAll(".view").forEach((v) => (v.hidden = v.id !== `view-${t.dataset.view}`));
    pop.hidden = true;
  };
});

// ── Start ─────────────────────────────────────────────────────────────────

init()
  .then(() => {
    ready = true;
    words = JSON.parse(wordbook());
    drawWordbook();
    src.value = "I see the stone.";
    run();
  })
  .catch((e) => {
    status.textContent = "Couldn't load the translator";
    console.error(e);
  });

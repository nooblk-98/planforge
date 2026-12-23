/** Light syntax colours for the changes view. One line at a time, so a long block comment is only coloured where it shows its mark. */
export type Token = { text: string; kind: "" | "comment" | "string" | "number" | "keyword" };

const WORDS = new Set(
  ("abstract as async await break case catch class const continue crate debugger def default del delete do elif else enum except export " +
    "extends extern false final finally fn for from func function global go goto if impl implements import in instanceof interface is lambda " +
    "let loop match mod move mut namespace new nil None not null or and override package pass private protected pub public raise readonly ref " +
    "return self Self static struct super switch this throw trait true True False try type typeof undefined union unsafe use using var void " +
    "where while with yield").split(" "),
);
const SLASH = new Set("js jsx ts tsx mjs cjs mts cts rs go java kt kts swift c h cc cpp hpp cs php scala dart css scss less json jsonc".split(" "));
const HASH = new Set("py rb sh bash zsh ps1 yml yaml toml ini conf dockerfile makefile r pl".split(" "));
const MARKUP = new Set("html htm xml svg vue svelte".split(" "));

const STRING = String.raw`"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|` + "`(?:\\\\.|[^`\\\\])*`";
const REST = String.raw`\b\d[\w.]*\b|[A-Za-z_$][\w$]*`;
const rules = (comment: string, string = STRING) => new RegExp(`(${comment})|(${string})|(${REST})`, "g");
const SLASHES = rules(String.raw`\/\/.*|\/\*.*?(?:\*\/|$)|^\s*\*(?:\s.*|\/)?$`);
// In Rust a lone quote mark starts a lifetime, so only a whole character counts.
const RUST = rules(String.raw`\/\/.*|\/\*.*?(?:\*\/|$)`, String.raw`"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])'`);
const HASHES = rules(String.raw`(?<!\S)#.*`);
const TAGS = rules("<!--.*?(?:-->|$)");

function ruleFor(file: string) {
  const name = file.split("/").pop()!.toLowerCase();
  const kind = name.includes(".") ? name.split(".").pop()! : name;
  if (kind === "rs") return RUST;
  if (SLASH.has(kind)) return SLASHES;
  if (HASH.has(kind)) return HASHES;
  return MARKUP.has(kind) ? TAGS : null;
}

export function tokens(line: string, file: string): Token[] {
  const rule = ruleFor(file);
  if (!rule || line.length > 1000) return [{ text: line, kind: "" }];
  const markup = rule === TAGS;
  const out: Token[] = [];
  let at = 0;
  for (const match of line.matchAll(rule)) {
    const [text, comment, string] = match;
    const kind = comment
      ? "comment"
      : string
        ? "string"
        : /^\d/.test(text)
          ? "number"
          : // In a page, words are mostly text.
            !markup && WORDS.has(text)
            ? "keyword"
            : "";
    if (!kind) continue;
    if (match.index > at) out.push({ text: line.slice(at, match.index), kind: "" });
    out.push({ text, kind });
    at = match.index + text.length;
  }
  if (at < line.length) out.push({ text: line.slice(at), kind: "" });
  return out;
}

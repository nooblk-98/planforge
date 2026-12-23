import type { ReactNode } from "react";
import { cn } from "./ui";

/** Code, bold, italic and links inside a line. A link shows its address on hover. */
function inline(text: string): ReactNode[] {
  return text.split(/(`[^`]+`|\*\*[^*]+\*\*|(?<![\w*])\*[^*\s][^*]*\*(?![\w*])|\[[^\]]+\]\([^)\s]+\))/).map((part, i) => {
    if (i % 2 === 0) return part;
    if (part[0] === "`") return <code key={i} className="rounded bg-accent px-1 py-px font-mono text-[0.9em] break-words">{part.slice(1, -1)}</code>;
    if (part.startsWith("**")) return <strong key={i} className="font-semibold">{inline(part.slice(2, -2))}</strong>;
    if (part[0] === "*") return <em key={i}>{part.slice(1, -1)}</em>;
    const [, label, address] = /^\[(.+)\]\((.+)\)$/.exec(part)!;
    return <span key={i} title={address} className="underline decoration-dotted underline-offset-2">{label}</span>;
  });
}

const ITEM = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;
const RULE = /^\s*\|?[\s:|-]*-[\s:|-]*$/;
const cells = (row: string) => row.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());

/**
 * What an agent wrote, laid out: headings, lists, code and tables. It builds elements only,
 * so nothing in the text can become a page's own HTML.
 * `breaks` keeps single line breaks, as in a chat. Without it a paragraph flows.
 */
export function Markdown({ text, breaks = true, className }: { text: string; breaks?: boolean; className?: string }) {
  const lines = text.replace(/\r/g, "").trim().split("\n");
  const out: ReactNode[] = [];
  const glue = breaks ? "\n" : " ";
  let i = 0;
  while (i < lines.length) {
    const line = lines[i]!;
    const key = i;
    const fence = /^\s*(```+|~~~+)/.exec(line);
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    if (!line.trim()) {
      i++;
    } else if (fence) {
      const code: string[] = [];
      for (i++; i < lines.length && !lines[i]!.trim().startsWith(fence[1]!); i++) code.push(lines[i]!);
      i++;
      out.push(<pre key={key} className="m-0 overflow-x-auto rounded-lg border bg-muted p-2.5 font-mono text-xs leading-5">{code.join("\n")}</pre>);
    } else if (heading) {
      out.push(<p key={key} className={cn("m-0 font-semibold", heading[1]!.length < 3 && "text-[1.05em]")}>{inline(heading[2]!)}</p>);
      i++;
    } else if (line.includes("|") && RULE.test(lines[i + 1] ?? "") && lines[i + 1]!.includes("|")) {
      const head = cells(line);
      const rows: string[][] = [];
      for (i += 2; i < lines.length && lines[i]!.includes("|"); i++) rows.push(cells(lines[i]!));
      out.push(
        <div key={key} className="overflow-x-auto">
          <table className="border-collapse text-[0.95em]">
            <thead>
              <tr>{head.map((c, n) => <th key={n} className="border px-2 py-1 text-left font-medium">{inline(c)}</th>)}</tr>
            </thead>
            <tbody>
              {rows.map((row, r) => (
                <tr key={r}>{row.map((c, n) => <td key={n} className="border px-2 py-1 align-top">{inline(c)}</td>)}</tr>
              ))}
            </tbody>
          </table>
        </div>,
      );
    } else if (ITEM.test(line)) {
      const items: { depth: number; mark: string; text: string }[] = [];
      for (; i < lines.length && lines[i]!.trim(); i++) {
        const item = ITEM.exec(lines[i]!);
        if (item) items.push({ depth: Math.min(Math.floor(item[1]!.length / 2), 4), mark: item[2]!, text: item[3]! });
        else items.at(-1)!.text += glue + lines[i]!.trim();
      }
      out.push(
        <div key={key} role="list" className="flex flex-col gap-1">
          {items.map((item, n) => (
            <div key={n} role="listitem" className="flex gap-2" style={{ marginLeft: `${item.depth * 1.1}rem` }}>
              <span className="min-w-3 shrink-0 text-right text-muted-foreground tabular-nums">{/\d/.test(item.mark) ? item.mark : "•"}</span>
              <span className="min-w-0 whitespace-pre-line">{inline(item.text)}</span>
            </div>
          ))}
        </div>,
      );
    } else {
      const words = [line.replace(/^>\s?/, "")];
      const quote = line.startsWith(">");
      for (i++; i < lines.length && lines[i]!.trim() && !ITEM.test(lines[i]!) && !/^(#{1,6}\s|\s*(```|~~~))/.test(lines[i]!); i++)
        words.push(lines[i]!.replace(/^>\s?/, ""));
      out.push(<p key={key} className={cn("m-0 whitespace-pre-line", quote && "border-l-2 pl-3 text-muted-foreground")}>{inline(words.join(glue))}</p>);
    }
  }
  return <div className={cn("flex min-w-0 flex-col gap-2 break-words", className)}>{out}</div>;
}

/** A unified diff from git, split into files and numbered lines. */
export type Line = { kind: "add" | "del" | "same" | "hunk"; text: string; before?: number; after?: number };
export type FileDiff = { name: string; status: "new" | "deleted" | ""; added: number; removed: number; lines: Line[] };

export function parseDiff(diff: string): FileDiff[] {
  return diff
    .split(/^(?=diff --git )/m)
    .filter(Boolean)
    .map((text) => {
      const raw = text.split("\n");
      const file: FileDiff = { name: raw[0]?.split(" b/").pop() ?? "file", status: "", added: 0, removed: 0, lines: [] };
      let before = 0;
      let after = 0;
      let inHunk = false;
      for (const line of raw) {
        const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(line);
        if (hunk) {
          inHunk = true;
          before = Number(hunk[1]);
          after = Number(hunk[2]);
          file.lines.push({ kind: "hunk", text: line });
        } else if (!inHunk) {
          if (line.startsWith("new file")) file.status = "new";
          if (line.startsWith("deleted file")) file.status = "deleted";
        } else if (line[0] === "+") {
          file.added++;
          file.lines.push({ kind: "add", text: line.slice(1), after: after++ });
        } else if (line[0] === "-") {
          file.removed++;
          file.lines.push({ kind: "del", text: line.slice(1), before: before++ });
        } else if (line[0] === " ") {
          file.lines.push({ kind: "same", text: line.slice(1), before: before++, after: after++ });
        }
      }
      return file;
    });
}

export type Row = { left?: Line; right?: Line; hunk?: Line };

/** Pairs removed and added lines side by side for the split view. */
export function splitRows(lines: Line[]): Row[] {
  const rows: Row[] = [];
  let dels: Line[] = [];
  let adds: Line[] = [];
  const flush = () => {
    for (let i = 0; i < Math.max(dels.length, adds.length); i++) rows.push({ left: dels[i], right: adds[i] });
    dels = [];
    adds = [];
  };
  for (const line of lines) {
    if (line.kind === "del") dels.push(line);
    else if (line.kind === "add") adds.push(line);
    else {
      flush();
      rows.push(line.kind === "hunk" ? { hunk: line } : { left: line, right: line });
    }
  }
  flush();
  return rows;
}

export const totals = (files: FileDiff[]) => ({
  added: files.reduce((sum, f) => sum + f.added, 0),
  removed: files.reduce((sum, f) => sum + f.removed, 0),
});

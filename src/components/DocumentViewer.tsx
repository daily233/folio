import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import type { PDFDocumentProxy, RenderTask } from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { formatBytes } from "../lib/fileTypes";
import { isTauriEnv, vaultApi } from "../lib/tauri";
import type { Asset, DocumentPreview, DocumentSummary } from "../types/vault";

type Props = { asset: Asset; onOpen: () => void; onSummary: (info: DocumentSummary) => void };

function Copy({ text }: { text: string }) {
  const [label, setLabel] = useState("复制正文");
  return <button disabled={!text} onClick={async () => {
    try { await navigator.clipboard.writeText(text); setLabel("已复制"); }
    catch { setLabel("复制失败"); }
    window.setTimeout(() => setLabel("复制正文"), 1500);
  }}>{label}</button>;
}

function TextReader({ text }: { text: string }) {
  const [query, setQuery] = useState("");
  const body = useRef<HTMLPreElement>(null);
  const matches = useMemo(() => {
    if (!query) return [text];
    const parts: string[] = [];
    let start = 0;
    while (parts.length < 2000) {
      const pos = text.indexOf(query, start);
      if (pos < 0) break;
      parts.push(text.slice(start, pos), query);
      start = pos + query.length;
    }
    parts.push(text.slice(start));
    return parts;
  }, [query, text]);
  useEffect(() => {
    body.current?.querySelector("mark")?.scrollIntoView({ block: "center" });
  }, [matches]);
  return <>
    <div className="reader-bar">
      <input placeholder="搜索正文" value={query} onChange={e => setQuery(e.target.value)}
        className="bg-black/20 px-2 py-1 rounded border border-white/10 w-36" />
      {query && <span>{Math.floor(matches.length / 2)}{matches.length > 2000 ? "+" : ""} 处</span>}
      <Copy text={text} />
    </div>
    <pre ref={body} className="overflow-auto flex-1 whitespace-pre-wrap break-all p-4 leading-6 select-text">
      {text ? matches.map((s, i) => i % 2 ? <mark key={i} className="bg-amber-300">{s}</mark> : s) : "没有可提取的正文"}
    </pre>
  </>;
}

function PdfReader({ pdf }: { pdf: PDFDocumentProxy }) {
  const [page, setPage] = useState(1);
  const [zoom, setZoom] = useState<number | null>(null);
  const [width, setWidth] = useState(0);
  const [scale, setScale] = useState(1);
  const [textMode, setTextMode] = useState<"page" | "all" | null>(null);
  const [text, setText] = useState<string>();
  const [error, setError] = useState(false);
  const holder = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    if (!holder.current || textMode) return;
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    observer.observe(holder.current);
    return () => observer.disconnect();
  }, [textMode]);

  useEffect(() => {
    if (textMode || !width) return;
    let cancelled = false;
    let task: RenderTask | undefined;
    setError(false);
    pdf.getPage(page).then(async sheet => {
      if (cancelled || !canvas.current) return;
      const base = sheet.getViewport({ scale: 1 });
      const factor = zoom ?? Math.max(0.05, (width - 24) / base.width);
      setScale(factor);
      const view = sheet.getViewport({ scale: factor });
      const ratio = Math.min(window.devicePixelRatio || 1, Math.sqrt(16e6 / (view.width * view.height)),
        8192 / Math.max(view.width, view.height));
      const el = canvas.current;
      el.width = Math.ceil(view.width * ratio);
      el.height = Math.ceil(view.height * ratio);
      el.style.width = view.width + "px";
      el.style.height = view.height + "px";
      if (holder.current) holder.current.scrollTop = 0;
      task = sheet.render({ canvasContext: el.getContext("2d")!, viewport: view, transform: [ratio, 0, 0, ratio, 0, 0] });
      await task.promise;
    }).catch(() => { if (!cancelled) setError(true); });
    return () => { cancelled = true; task?.cancel(); };
  }, [pdf, page, width, zoom, textMode]);

  useEffect(() => {
    if (!textMode || text !== undefined) return;
    let cancelled = false;
    async function extract() {
      let result = "";
      for (let i = textMode === "page" ? page : 1; i <= (textMode === "page" ? page : pdf.numPages); i++) {
        if (cancelled) return;
        if ((textMode === "all" && i > 300) || result.length >= 500000) { result += "\n… 已截断"; break; }
        const data = await (await pdf.getPage(i)).getTextContent();
        result += data.items.map(item => "str" in item ? item.str + (item.hasEOL ? "\n" : "") : "").join("") + "\n";
      }
      if (!cancelled) setText(result.trim().slice(0, 500000) + (result.length > 500000 ? "\n… 已截断" : "") || "无可提取文本");
    }
    extract().catch(() => { if (!cancelled) setText("文本提取失败"); });
    return () => { cancelled = true; };
  }, [pdf, page, textMode, text]);

  return <>
    <div className="reader-bar">
      {!textMode && <>
        <button disabled={page <= 1} onClick={() => setPage(page - 1)}>上一页</button>
        <span>{page} / {pdf.numPages}</span>
        <button disabled={page >= pdf.numPages} onClick={() => setPage(page + 1)}>下一页</button>
        <button onClick={() => setZoom(Math.max(.1, scale - .15))}>−</button>
        <button title="恢复 100%" onClick={() => setZoom(1)}>{Math.round(scale * 100)}%</button>
        <button onClick={() => setZoom(Math.min(5, scale + .15))}>+</button>
        <button onClick={() => setZoom(null)}>适应宽度</button>
      </>}
      {textMode ? <button onClick={() => { setTextMode(null); setText(undefined); }}>返回页面</button> :
        <><button onClick={() => setTextMode("page")}>本页文本</button>
          <button onClick={() => setTextMode("all")}>正文文本</button></>}
    </div>
    {textMode ? text === undefined ? <p>正在提取正文…</p> : <TextReader text={text} /> :
      <div ref={holder} className="flex-1 overflow-auto py-2">
        {error && <p>此页无法渲染，请在默认应用打开</p>}
        <canvas ref={canvas} className="mx-auto max-w-none" hidden={error} />
      </div>}
  </>;
}

function Sheets({ sheets }: Pick<DocumentPreview, "sheets">) {
  const [index, setIndex] = useState(0);
  const sheet = sheets[index];
  if (!sheet) return <p>没有工作表</p>;
  return <>
    <div className="reader-bar">
      {sheets.map((s, i) => <button key={i} aria-pressed={i === index} onClick={() => setIndex(i)}>{s.name}</button>)}
      <span>{sheet.totalRows} 行 × {sheet.totalCols} 列 {sheet.truncated && "· 部分显示"}</span>
    </div>
    <div key={index} className="flex-1 overflow-auto">
      <table className="w-full text-left border-separate border-spacing-0">
        <tbody>{sheet.rows.map((row, r) => <tr key={r} className="even:bg-white/3">
          {Array.from({ length: Math.min(50, sheet.totalCols) }, (_, c) => {
            const Cell = r ? "td" : "th";
            return <Cell key={c} title={row[c]} className="max-w-72 truncate p-2 border-r border-b border-white/10">{row[c]}</Cell>;
          })}
        </tr>)}</tbody>
      </table>
    </div>
  </>;
}

function stats(d: DocumentPreview) {
  switch (d.kind) {
    case "pdf": case "pptx": return d.pageCount ? d.pageCount + " 页" : "";
    case "spreadsheet": return d.pageCount + " 张表";
    case "docx": return d.wordCount + " 字 · " + d.paragraphs.length + " 段";
    case "text": return d.lineCount + " 行 · " + d.charCount + " 字符";
    default: return "暂不支持正文预览";
  }
}

export function DocumentViewer({ asset, onOpen, onSummary }: Props) {
  const [doc, setDoc] = useState<DocumentPreview>();
  const [pdf, setPdf] = useState<PDFDocumentProxy>();
  const [error, setError] = useState("");
  const { absPath, demoText } = asset;
  useEffect(() => {
    let cancelled = false;
    let task: ReturnType<typeof import("pdfjs-dist").getDocument> | undefined;
    async function load() {
      const d: DocumentPreview = isTauriEnv() ? await vaultApi.readDocumentPreview(absPath) : {
        kind: demoText ? "text" : "unsupported", textContent: demoText ?? "", truncated: false,
        charCount: demoText?.length, lineCount: demoText?.split("\n").length, sheets: [], slides: [], paragraphs: [],
      };
      if (cancelled) return;
      if (d.kind === "pdf" && d.fileSize) {
        const lib = await import("pdfjs-dist");
        if (cancelled) return;
        lib.GlobalWorkerOptions.workerSrc = workerUrl;
        const range = new lib.PDFDataRangeTransport(d.fileSize, null, true);
        range.requestDataRange = async (begin, end) => {
          try {
            // PDF.js can coalesce consecutive ranges into one request.
            const data = new Uint8Array(end - begin);
            for (let offset = begin; offset < end && !cancelled;) {
              const length = Math.min(end - offset, 4 * 1024 * 1024);
              const bytes = await invoke<ArrayBuffer>("read_pdf_chunk", { path: absPath, offset, length });
              if (bytes.byteLength !== length) throw new Error("PDF 文件已变更");
              data.set(new Uint8Array(bytes), offset - begin);
              offset += length;
            }
            if (!cancelled) range.onDataRange(begin, data);
          } catch {
            if (!cancelled) {
              setDoc(undefined);
              setError("PDF 分片读取失败，请重新打开");
              cancelled = true;
              void task?.destroy();
            }
          }
        };
        task = lib.getDocument({ range, rangeChunkSize: 256 * 1024, disableAutoFetch: true,
          disableStream: true, isEvalSupported: false, cMapPacked: true,
          cMapUrl: new URL("/pdf/cmaps/", location.href).href,
          standardFontDataUrl: new URL("/pdf/standard_fonts/", location.href).href });
        const file = await task.promise;
        if (cancelled) return;
        setPdf(file);
        setDoc({ ...d, pageCount: file.numPages });
        const metadata = await file.getMetadata().catch(() => null);
        if (cancelled) return;
        const info = metadata?.info as { Title?: string; Author?: string } | undefined;
        d.title ||= info?.Title;
        d.author ||= info?.Author;
        d.pageCount = file.numPages;
      }
      if (!cancelled) {
        setDoc(d);
        onSummary({ path: absPath, title: d.title, author: d.author, stats: stats(d) });
      }
    }
    load().catch(() => {
      if (!cancelled) setError("文件加密、损坏或无法读取，请在默认应用打开");
    });
    return () => { cancelled = true; void task?.destroy(); };
  }, [absPath, demoText, onSummary]);

  return <div className="reader w-full h-full min-h-0 flex flex-col gap-2 text-xs text-zinc-200 select-text">
    <div className="reader-bar">
      <span className="truncate max-w-60" title={doc?.title || asset.name}>{doc?.title || asset.name}</span>
      {doc?.author && <span className="truncate max-w-36">{doc.author}</span>}
      {doc && <span>{stats(doc)}</span>}
      <span>{formatBytes(asset.sizeBytes)}</span>
      {doc?.truncated && doc.kind !== "pdf" && <span>{doc.kind === "text" ? "仅预览前 512 KiB" : "预览已截断"}</span>}
      {(doc?.kind === "pptx" || doc?.kind === "docx") && <Copy text={doc.textContent} />}
      <button className="ml-auto" onClick={onOpen}>在默认应用打开</button>
    </div>
    {!doc && <p className="m-auto text-zinc-400">{error || "读取中…"}</p>}
    {doc?.kind === "pdf" && pdf && <PdfReader pdf={pdf} />}
    {doc?.kind === "text" && <TextReader text={doc.textContent} />}
    {doc?.kind === "spreadsheet" && <Sheets sheets={doc.sheets} />}
    {doc?.kind === "docx" && <article className="overflow-auto flex-1 bg-[#202026] rounded-lg p-6">
      {doc.paragraphs.map(({ level, text }, i) => <p key={i} role={level ? "heading" : undefined}
        aria-level={level || undefined} style={{ fontSize: level ? Math.max(15, 24 - level * 2) : 14 }}
        className={`max-w-2xl mx-auto whitespace-pre-wrap break-words leading-relaxed mb-3 ${level ? "font-semibold mt-4" : ""}`}>{text}</p>)}
    </article>}
    {doc?.kind === "pptx" && <div className="flex-1 overflow-auto space-y-3">
      {doc.slides.map(s => <article key={s.index} className="bg-[#202026] rounded-lg p-6 space-y-3 break-words">
        <div className="text-zinc-500">{s.index} / {doc.pageCount}</div>
        <h3 className="font-semibold text-lg">{s.title}</h3>
        {s.texts.map((t, i) => <p key={i} className="text-sm">{t}</p>)}
      </article>)}
    </div>}
  </div>;
}

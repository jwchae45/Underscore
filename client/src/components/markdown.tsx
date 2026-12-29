import { memo } from "react"
import type { Nodes, Root } from "mdast"
import ReactMarkdown, { defaultUrlTransform, type Components } from "react-markdown"
import remarkGfm from "remark-gfm"
import remarkMath from "remark-math"
import rehypeHighlight from "rehype-highlight"
import rehypeKatex from "rehype-katex"
import { openUrl } from "@tauri-apps/plugin-opener"
import { MermaidDiagram, unwrapMermaidPre } from "@/components/mermaid-diagram"
import { NotePicture } from "@/components/reader/note-picture"
import { isMermaid } from "@/lib/mermaid"
import { regionOf } from "@/lib/note-regions"

/** Gives `$$...$$` a line of its own. `remark-math` does so only when the dollars stand on lines of their own. */
function remarkDisplayMath() {
  return (tree: Root, file: { toString(): string }) => {
    const source = file.toString()
    const visit = (node: Nodes) => {
      if (node.type === "inlineMath" && source.startsWith("$$", node.position?.start.offset)) {
        node.data = { ...node.data, hProperties: { className: ["math-display"] } }
      }
      if ("children" in node) node.children.forEach(visit)
    }
    visit(tree)
  }
}

const addressOf = (url: string) => (regionOf(url) ? url : defaultUrlTransform(url))

const COMPONENTS: Components = {
  img: ({ src, alt = "", ...props }) => {
    const part = typeof src === "string" ? regionOf(src) : null
    return part ? <NotePicture {...part} label={alt} /> : <img src={src} alt={alt} title={props.title} />
  },
  a: ({ href, children }) => (
    <a
      href={href}
      title={href}
      onClick={(e) => {
        e.preventDefault()
        if (href && /^https?:/.test(href)) void openUrl(href).catch(() => {})
      }}
    >
      {children}
    </a>
  ),
  table: ({ children }) => (
    // `thin-scroll` keeps room at the right for a vertical bar, which a table never has.
    <div className="thin-scroll my-[0.4em] overflow-x-auto rounded-[4px] border [scrollbar-gutter:auto]!">
      <table className="w-full border-hidden">{children}</table>
    </div>
  ),
  pre: ({ children }) =>
    unwrapMermaidPre(children) ?? (
      <pre dir="ltr" className="thin-scroll overflow-x-auto rounded-[4px] bg-foreground/5">
        {children}
      </pre>
    ),
  code: ({ className, children }) =>
    isMermaid(className) ? (
      <MermaidDiagram code={String(children ?? "").replace(/\n$/, "")} />
    ) : (
      <code dir="ltr" className={className}>
        {children}
      </code>
    ),
}

export const MarkdownContent = memo(function MarkdownContent({ content }: { content: string }) {
  const cleaned = content.replace(/<!--.*?-->/gs, "").trimEnd()
  return (
    <div className={"note-markdown"} style={{ textAlign: "start" }}>
      <ReactMarkdown
        remarkPlugins={[remarkGfm, remarkMath, remarkDisplayMath]}
        rehypePlugins={[rehypeKatex, [rehypeHighlight, { plainText: ["mermaid"] }]]}
        components={COMPONENTS}
        urlTransform={addressOf}
      >
        {cleaned}
      </ReactMarkdown>
    </div>
  )
})

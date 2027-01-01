import type { SVGProps } from "react"

/** One icon for one function, wherever it is offered. */
export {
  BookA as TermsIcon,
  BookOpen as OpenPaperIcon,
  Camera as CaptureIcon,
  Columns2 as SideBySideIcon,
  Crop as CropIcon,
  ExternalLink as BrowserIcon,
  Globe as SiteIcon,
  Highlighter as HighlightIcon,
  Image as FloatsIcon,
  Cpu as ModelsIcon,
  List as ContentsIcon,
  MessageSquareText as MemoIcon,
  Quote as ReferencesIcon,
  RotateCw as UpdateIcon,
  Sigma as FormulasIcon,
  StickyNote as NoteIcon,
  TextSearch as MeaningIcon,
  ZoomIn as ZoomInIcon,
  ZoomOut as ZoomOutIcon,
} from "lucide-react"

/** The mark of GitHub, which Lucide does not have. */
export function GitHubIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg viewBox="0 0 16 16" width={24} height={24} fill="currentColor" aria-hidden {...props}>
      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
    </svg>
  )
}

/** Something written with the caret after it, drawn like the icons of Lucide. */
function Written({ letter, ...props }: SVGProps<SVGSVGElement> & { letter: string }) {
  return (
    <svg viewBox="0 0 24 24" width={24} height={24} fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden {...props}>
      <path d={letter} />
      <path d="M17 4c1.5 0 2.5.6 2.5 2 0-1.4 1-2 2.5-2M17 20c1.5 0 2.5-.6 2.5-2 0 1.4 1 2 2.5 2M19.5 6v12" />
    </svg>
  )
}

export const TextBoxIcon = (props: SVGProps<SVGSVGElement>) => <Written letter="M3 8V6h11v2M8.5 6v12M6.5 18h4" {...props} />

/** The f of a formula. */
export const FormulaBoxIcon = (props: SVGProps<SVGSVGElement>) => (
  <Written letter="M13.5 5.6c-.3-1-1-1.6-1.9-1.6-1.7 0-2.4 1.3-2.8 3.4L6.9 16.6c-.4 2.1-1.1 3.4-2.8 3.4-.9 0-1.6-.6-1.9-1.6M4.8 10.5h7" {...props} />
)

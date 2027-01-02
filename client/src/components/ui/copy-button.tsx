import { useCallback, useEffect, useState } from "react"
import { Check, Copy } from "lucide-react"
import { IconButton } from "./icon-button"

/** How long a copy is acknowledged. */
const ACKNOWLEDGED_MS = 1500

/** Copies text, and says for a moment that it did. */
export function useCopy() {
  const [isCopied, setCopied] = useState(false)
  useEffect(() => {
    if (!isCopied) return
    const timer = setTimeout(() => setCopied(false), ACKNOWLEDGED_MS)
    return () => clearTimeout(timer)
  }, [isCopied])
  const copy = useCallback(async (text: string) => {
    await navigator.clipboard.writeText(text)
    setCopied(true)
  }, [])
  /** For text that is still to come, empty when there is none. WebKit only takes what it is given while a press is handled. */
  const copyLater = useCallback(async (text: Promise<string>) => {
    const written = text.then((text) => (text ? new Blob([text], { type: "text/plain" }) : Promise.reject(new Error("no text"))))
    await navigator.clipboard.write([new ClipboardItem({ "text/plain": written })])
    setCopied(true)
  }, [])
  return { isCopied, copy, copyLater }
}

interface Props {
  label: string
  /** Nothing can be copied while it is empty. */
  text: string | null
  /** Where the text is also copied without a press. */
  copier?: ReturnType<typeof useCopy>
  className?: string
}

export function CopyButton({ label, text, copier, className }: Props) {
  const own = useCopy()
  const { isCopied, copy } = copier ?? own
  return (
    <IconButton size="row" label={label} disabled={!text} onClick={() => text && void copy(text)} className={className}>
      {isCopied ? <Check /> : <Copy />}
    </IconButton>
  )
}

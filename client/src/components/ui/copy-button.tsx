import { useEffect, useState } from "react"
import { Check, Copy } from "lucide-react"
import { IconButton } from "./icon-button"

/** How long a copy is acknowledged. */
const ACKNOWLEDGED_MS = 1500

/**
 * Copies text that is still to come. WebKit only takes what it is given while a press is handled. Fails when there is
 * none in the end.
 */
export function copyWhenThere(text: Promise<string>): Promise<void> {
  const written = text.then((text) => (text ? new Blob([text], { type: "text/plain" }) : Promise.reject(new Error("no text"))))
  return navigator.clipboard.write([new ClipboardItem({ "text/plain": written })])
}

interface Props {
  label: string
  /** Nothing can be copied while it is empty. */
  text: string | null
  className?: string
}

/** Copies text, and says for a moment that it did. */
export function CopyButton({ label, text, className }: Props) {
  const [isCopied, setCopied] = useState(false)
  useEffect(() => {
    if (!isCopied) return
    const timer = setTimeout(() => setCopied(false), ACKNOWLEDGED_MS)
    return () => clearTimeout(timer)
  }, [isCopied])
  async function copy(text: string) {
    await navigator.clipboard.writeText(text)
    setCopied(true)
  }

  return (
    <IconButton size="row" label={label} disabled={!text} onClick={() => text && void copy(text)} className={className}>
      {isCopied ? <Check /> : <Copy />}
    </IconButton>
  )
}

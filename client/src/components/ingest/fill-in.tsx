import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Loader2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import * as api from "@/lib/api"
import type { FoundPaper } from "@/lib/types"
import { PaperField } from "./paper-field"

/** Finds a paper by its title or address, to fill in what is known of it. */
export function FillIn({ onFound }: { onFound: (found: FoundPaper) => void | Promise<void> }) {
  const { t } = useTranslation()
  const [text, setText] = useState("")
  const [isAddress, setIsAddress] = useState(false)
  const [isLooking, setLooking] = useState(false)
  const [error, setError] = useState<unknown>(null)

  useEffect(() => {
    let isCurrent = true
    void api.isAddress(text).then((is) => isCurrent && setIsAddress(is))
    return () => {
      isCurrent = false
    }
  }, [text])

  async function look(address: string) {
    setLooking(true)
    setError(null)
    try {
      await onFound(await api.paperAt(address))
      setText("")
    } catch (err) {
      setError(err)
    } finally {
      setLooking(false)
    }
  }

  return (
    <form
      className="space-y-2"
      onSubmit={(e) => {
        e.preventDefault()
        if (isAddress && !isLooking) void look(text.trim())
      }}
    >
      <div className="flex items-start gap-2">
        <PaperField
          value={text}
          isTitle={!isAddress}
          disabled={isLooking}
          onChange={(next) => {
            // It is one paper, however its title was copied.
            setText(next.replace(/\s*\n\s*/g, " "))
            setError(null)
          }}
          onChoose={(work) => void look(work.openalex_id)}
        />
        <Button type="submit" variant="outline" disabled={!isAddress || isLooking}>
          {isLooking && <Loader2 className="animate-spin" />}
          {t("ingest.fillIn")}
        </Button>
      </div>
      {error !== null && <Failure error={error} className="text-label" />}
    </form>
  )
}

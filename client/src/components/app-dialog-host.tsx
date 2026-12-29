import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { useAppDialogStore } from "@/stores/app-dialog-store"

/** The rest of a double click or of a key that is held down. What it began with may have answered the question before. */
function isLate(event: Event): boolean {
  if (event instanceof MouseEvent) return event.detail > 1
  return event instanceof KeyboardEvent && event.repeat
}

/** Shows the questions of `useAppDialog`. Mounted once. */
export function AppDialogHost() {
  const { t } = useTranslation()
  const current = useAppDialogStore((s) => s.current)
  const answer = useAppDialogStore((s) => s.answer)
  // The answered question stays in the dialog while it fades out.
  const [shown, setShown] = useState(current)
  if (current && current !== shown) setShown(current)

  const safest = useRef<HTMLButtonElement>(null)
  // The dialog sets the focus only when it opens, and it stays open from one question to the next.
  useEffect(() => safest.current?.focus(), [shown])

  if (!shown) return null
  const isDestructive = shown.variant === "destructive"

  function reply(isConfirmed: boolean, event: Event) {
    if (shown && !isLate(event)) answer(shown, isConfirmed)
  }

  return (
    <Dialog open={current !== null} onOpenChange={(open, { event }) => !open && reply(false, event)}>
      <DialogContent
        showCloseButton={false}
        initialFocus={safest}
        // The click that a held key makes on a button does not tell that the key was held.
        onKeyDown={(e) => e.repeat && (e.key === "Enter" || e.key === " ") && e.preventDefault()}
      >
        <DialogHeader>
          <DialogTitle>{shown.title ?? t("common.confirm")}</DialogTitle>
          <DialogDescription className="whitespace-pre-wrap wrap-anywhere">{shown.message}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button ref={isDestructive ? safest : undefined} variant="outline" onClick={(e) => reply(false, e.nativeEvent)}>
            {shown.cancelLabel ?? t("common.cancel")}
          </Button>
          <Button
            ref={isDestructive ? undefined : safest}
            variant={isDestructive ? "destructive" : "default"}
            onClick={(e) => reply(true, e.nativeEvent)}
          >
            {shown.confirmLabel ?? t("common.ok")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

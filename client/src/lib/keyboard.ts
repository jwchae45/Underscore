import type { KeyboardEvent as ReactKeyboardEvent } from "react"

/** Chromium sends the key that commits a composition with this code and without `isComposing`. */
const IME_KEY_CODE = 229

export function isImeComposing(event: KeyboardEvent | ReactKeyboardEvent): boolean {
  const { isComposing, keyCode } = "nativeEvent" in event ? event.nativeEvent : event
  return isComposing || keyCode === IME_KEY_CODE
}

const TYPED_IN = [
  "textarea",
  "[role=textbox]",
  `input${["button", "checkbox", "color", "file", "hidden", "image", "radio", "range", "reset", "submit"]
    .map((type) => `:not([type=${type}])`)
    .join("")}`,
].join()

/** Also when the target is within a text input. */
export function isTextInput(target: EventTarget | null): boolean {
  let node = target instanceof Node ? target : null
  while (node && !(node instanceof HTMLElement)) node = node.parentNode
  return node !== null && (node.isContentEditable || node.closest(TYPED_IN) !== null)
}

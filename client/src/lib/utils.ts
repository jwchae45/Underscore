import { clsx, type ClassValue } from "clsx"
import { extendTailwindMerge } from "tailwind-merge"

/** Without their names a size of `index.css` counts as a color and removes the color next to it. */
const merge = extendTailwindMerge({
  extend: {
    theme: { text: ["display", "title", "body", "label"], spacing: ["icon", "target", "row-target"] },
  },
})

export function cn(...inputs: ClassValue[]) {
  return merge(clsx(inputs))
}

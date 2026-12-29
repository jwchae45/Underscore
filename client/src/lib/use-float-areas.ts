import { useEffect, useState } from "react"
import { useReaderStore } from "@/stores/reader-store"
import * as api from "./api"
import type { Bounds, DocumentLink, Float, FloatArea, PageSize } from "./types"

/** Some areas end a little inside of the last line of the caption. */
const MARGIN_PT = 4

const asked = new Map<string, Promise<FloatArea[]>>()

function areasOn(paperKey: string, page: number): Promise<FloatArea[]> {
  const key = `${paperKey} ${page}`
  const areas = asked.get(key) ?? api.floatAreas(paperKey, page)
  asked.set(key, areas)
  areas.catch(() => asked.delete(key))
  return areas
}

/**
 * Where the figures and tables of some pages are, or null while it is asked for. Pages that were not searched yet are
 * left out, because searching one takes longer than anybody waits.
 */
export function useFloatAreas(paperKey: string | undefined, pages: number[]): ReadonlyMap<number, FloatArea[]> | null {
  const searched = useReaderStore((s) => [...new Set(pages)].filter((page) => s.formulas.has(page)).join())
  const wanted = `${paperKey} ${searched}`
  const [found, setFound] = useState<{ wanted: string; areas: Map<number, FloatArea[]> } | null>(null)
  useEffect(() => {
    if (!paperKey || !searched) return
    let isCurrent = true
    const ask = async (page: number) => [page, await areasOn(paperKey, page).catch(() => [])] as const
    void Promise.all(searched.split(",").map(Number).map(ask)).then((areas) => {
      if (isCurrent) setFound({ wanted, areas: new Map(areas) })
    })
    return () => {
      isCurrent = false
    }
  }, [paperKey, searched, wanted])
  if (!searched) return NONE
  return found?.wanted === wanted ? found.areas : null
}

const NONE: ReadonlyMap<number, FloatArea[]> = new Map()

/** The area of the figure or table that begins at a place, with its caption. */
export function areaAt(
  { kind, target }: Pick<DocumentLink, "kind" | "target">,
  floats: Float[],
  areas: ReadonlyMap<number, FloatArea[]>,
  page: PageSize,
): Bounds | null {
  const float = floats.find((one) => one.kind === kind && one.target.page === target.page && one.target.y === target.y)
  const area = float && areas.get(target.page)?.find((one) => one.kind === kind && one.label === float.label)
  if (!area) return null
  const x = Math.max(0, area.bounds.x - MARGIN_PT)
  const y = Math.max(0, area.bounds.y - MARGIN_PT)
  const right = Math.min(page.width, area.bounds.x + area.bounds.w + MARGIN_PT)
  const bottom = Math.min(page.height, area.bounds.y + area.bounds.h + MARGIN_PT)
  return { x, y, w: right - x, h: bottom - y }
}

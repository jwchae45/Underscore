import { useEffect, useMemo } from "react"
import { create } from "zustand"
import { useReaderStore } from "@/stores/reader-store"
import * as api from "./api"
import { outputsOf } from "./extraction"
import type { Bounds, DocumentLink, Float, FloatArea, PageSize, PaperView } from "./types"

/** Some areas end a little inside of the last line of the caption. */
const MARGIN_PT = 4

interface Search {
  /** The page that is searched, or null when the search has ended. */
  page: number | null
  error: unknown
}

interface Found {
  /** By `keyOf`, as far as they were asked for. */
  areas: ReadonlyMap<string, FloatArea[]>
  /** The searches that the user asked for, by paper. */
  searches: ReadonlyMap<string, Search>
}

const useFound = create<Found>(() => ({ areas: new Map(), searches: new Map() }))
const asked = new Set<string>()
const keyOf = (paperKey: string, page: number) => `${paperKey} ${page}`

function keep(key: string, areas: FloatArea[]) {
  useFound.setState((s) => ({ areas: new Map(s.areas).set(key, areas) }))
}

function ask(paperKey: string, page: number) {
  const key = keyOf(paperKey, page)
  if (asked.has(key)) return
  asked.add(key)
  api.floatAreas(paperKey, page).then(
    (areas) => keep(key, areas),
    () => {
      asked.delete(key)
      keep(key, [])
    },
  )
}

const searchedPages = (pages: Iterable<number>) => [...pages].sort((a, b) => a - b).join()
const numbers = (pages: string) => (pages ? pages.split(",").map(Number) : [])

/**
 * Where the figures and tables of some pages are, or null while it is asked for. Pages that were not searched yet are
 * left out, because searching one takes longer than anybody waits.
 */
export function useFloatAreas(paperKey: string | undefined, pages: number[]): ReadonlyMap<number, FloatArea[]> | null {
  const searched = useReaderStore((s) => searchedPages([...new Set(pages)].filter((page) => s.formulas.has(page))))
  const areas = useFound((s) => s.areas)
  useEffect(() => {
    if (paperKey) numbers(searched).forEach((page) => ask(paperKey, page))
  }, [paperKey, searched])
  return useMemo(() => {
    const found = new Map<number, FloatArea[]>()
    for (const page of numbers(searched)) {
      const onPage = paperKey && areas.get(keyOf(paperKey, page))
      if (!onPage) return null
      found.set(page, onPage)
    }
    return found
  }, [paperKey, searched, areas])
}

/** The figures and tables of the paper that is read: those the PDF names, and those that only the pictures of its pages show. */
export function useFloats(): Float[] {
  const paper = useReaderStore((s) => s.paper)
  const searched = useReaderStore((s) => searchedPages(s.formulas.keys()))
  const areas = useFound((s) => s.areas)
  const paperKey = paper?.paper_key
  const { floats } = outputsOf(paper)
  useEffect(() => {
    if (paperKey) numbers(searched).forEach((page) => ask(paperKey, page))
  }, [paperKey, searched])
  return useMemo(() => {
    const nameOf = ({ kind, label }: Pick<Float, "kind" | "label">) => `${kind} ${label}`
    const named = new Set(floats.map(nameOf))
    const seen: Float[] = []
    for (let page = 1; paper && page <= paper.pages.length; page++) {
      for (const area of areas.get(keyOf(paper.paper_key, page)) ?? []) {
        if (named.has(nameOf(area))) continue
        named.add(nameOf(area))
        const { kind, label, start, y } = area
        seen.push({ kind, label, start, target: { page, y } })
      }
    }
    // The order of the PDF stays for those that it names.
    if (seen.length === 0) return floats
    return [...floats, ...seen].sort((a, b) => a.target.page - b.target.page || a.target.y - b.target.y)
  }, [paper, floats, areas])
}

/** The search of the paper that is read, if the user asked for one. */
export function useFloatSearch(): Search | null {
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  return useFound((s) => (paperKey && s.searches.get(paperKey)) || null)
}

/** Searches every page of a paper, also those that were searched before. */
export async function findFloatsAgain({ paper_key, pages }: PaperView) {
  const show = (search: Search) => useFound.setState((s) => ({ searches: new Map(s.searches).set(paper_key, search) }))
  try {
    for (let page = 1; page <= pages.length; page++) {
      show({ page, error: null })
      const areas = await api.floatAreasAgain(paper_key, page)
      asked.add(keyOf(paper_key, page))
      keep(keyOf(paper_key, page), areas)
    }
    show({ page: null, error: null })
  } catch (error) {
    show({ page: null, error })
  }
}

/** The area of the figure or table that begins at a place, with its caption. */
export function areaAt(
  { kind, target }: Pick<DocumentLink, "kind" | "target">,
  floats: Float[],
  areas: ReadonlyMap<number, FloatArea[]>,
  page: PageSize,
): Bounds | null {
  const float = floats.find((one) => one.kind === kind && one.target.page === target.page && one.target.y === target.y)
  const area = float && areas.get(target.page)?.find((one) => one.kind === kind && one.label === float.label)?.bounds
  if (!area) return null
  const x = Math.max(0, area.x - MARGIN_PT)
  const y = Math.max(0, area.y - MARGIN_PT)
  const right = Math.min(page.width, area.x + area.w + MARGIN_PT)
  const bottom = Math.min(page.height, area.y + area.h + MARGIN_PT)
  return { x, y, w: right - x, h: bottom - y }
}

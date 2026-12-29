import type { Bounds } from "./types"

/** A part of a page of the paper that a note belongs to, as the address of an image in its Markdown. */
export interface NoteRegion {
  page: number
  region: Bounds
}

const SCHEME = "region:"

export function regionAddress({ page, region: { x, y, w, h } }: NoteRegion): string {
  return `${SCHEME}${page}/${[x, y, w, h].map((points) => Math.round(points * 10) / 10).join(",")}`
}

/** Null for any other address. */
export function regionOf(address: string): NoteRegion | null {
  const [, page, ...box] = /^region:(\d+)\/([\d.]+),([\d.]+),([\d.]+),([\d.]+)$/.exec(address)?.map(Number) ?? []
  const [x, y, w, h] = box
  return page && w > 0 && h > 0 ? { page, region: { x, y, w, h } } : null
}

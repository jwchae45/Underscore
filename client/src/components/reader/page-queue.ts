import type { PageRange } from "./viewer-geometry"

interface Task {
  page: number
  rank: number
  run: () => Promise<void>
}

/** Comes when what was changed until now is on the screen. */
const shown = () => new Promise<void>((resolve) => requestAnimationFrame(() => setTimeout(resolve)))

/** Does the work for pages one piece at a time, nearest to the screen first, because PDFium does one thing at a time. */
export class PageQueue {
  /** The pages on the screen. */
  visible: PageRange = { first: 1, last: 1 }
  private readonly waiting = new Set<Task>()
  private isRunning = false
  /** How far from the screen a page may be to get its turn. */
  private reach = Infinity
  private frame = 0
  private timer: ReturnType<typeof setTimeout> | undefined

  /**
   * Holds back all pages until a frame goes by without another call, and those that are not on the screen until none came
   * for so long. What is drawn between two calls is of no use, and takes from the smoothness of what makes them.
   */
  holdBack(ms: number) {
    this.reach = -1
    cancelAnimationFrame(this.frame)
    clearTimeout(this.timer)
    this.frame = requestAnimationFrame(() => {
      this.frame = requestAnimationFrame(() => this.reachTo(0))
    })
    this.timer = setTimeout(() => {
      cancelAnimationFrame(this.frame)
      this.reachTo(Infinity)
    }, ms)
  }

  private reachTo(distance: number) {
    this.reach = distance
    void this.run()
  }

  /**
   * Hands the result of `work` to `done`, unless the returned function takes the task back first. Of the tasks for
   * equally near pages the one with the lowest rank goes first.
   */
  add<T>(page: number, rank: number, work: () => Promise<T>, done: (result: T) => void): () => void {
    let isWanted = true
    const task: Task = {
      page,
      rank,
      run: async () => {
        const result = await work()
        if (isWanted) done(result)
      },
    }
    this.waiting.add(task)
    void this.run()
    return () => {
      isWanted = false
      this.waiting.delete(task)
    }
  }

  private async run() {
    if (this.isRunning) return
    this.isRunning = true
    // Pages that appear together all have their tasks in before the first one is chosen.
    await null
    /** What was done last for a page on the screen, until it is seen. */
    let unseen: Task | null = null
    for (;;) {
      const waiting = [...this.waiting].filter((task) => this.distance(task) <= this.reach)
      if (waiting.length === 0) break
      const next = waiting.reduce((a, b) => (this.isBefore(b, a) ? b : a))
      if (unseen && this.isBefore(unseen, next)) {
        // The browser would bring it to the screen only after the rest.
        unseen = null
        await shown()
        continue
      }
      unseen = this.distance(next) === 0 ? next : null
      this.waiting.delete(next)
      // A page that cannot be read stays blank, and the others still get their turn.
      await next.run().catch(() => {})
    }
    this.isRunning = false
  }

  private isBefore(a: Task, b: Task): boolean {
    const nearer = this.distance(a) - this.distance(b)
    return nearer < 0 || (nearer === 0 && a.rank < b.rank)
  }

  private distance({ page }: Task): number {
    return Math.max(this.visible.first - page, 0, page - this.visible.last)
  }
}

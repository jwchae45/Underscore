import type { PageRange } from "./viewer-geometry"

interface Task {
  page: number
  rank: number
  run: () => Promise<void>
}

/** Does the work for pages one piece at a time, nearest to the screen first, because PDFium does one thing at a time. */
export class PageQueue {
  /** The pages on the screen. */
  visible: PageRange = { first: 1, last: 1 }
  private readonly waiting = new Set<Task>()
  private isRunning = false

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
    while (this.waiting.size > 0) {
      const next = [...this.waiting].reduce((a, b) => (this.isBefore(b, a) ? b : a))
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

import { create } from "zustand"

export interface ConfirmOptions {
  message: string
  title?: string
  confirmLabel?: string
  cancelLabel?: string
  variant?: "default" | "destructive"
}

export interface Question extends ConfirmOptions {
  resolve: (isConfirmed: boolean) => void
}

interface AppDialogStore {
  current: Question | null
  waiting: Question[]
  confirm: (options: ConfirmOptions) => Promise<boolean>
  /** Does nothing when the question is not the current one, because it was answered already. */
  answer: (question: Question, isConfirmed: boolean) => void
}

export const useAppDialogStore = create<AppDialogStore>((set, get) => ({
  current: null,
  waiting: [],
  confirm: (options) =>
    new Promise((resolve) => {
      const question = { ...options, resolve }
      set(({ current, waiting }) => (current ? { waiting: [...waiting, question] } : { current: question }))
    }),
  answer: (question, isConfirmed) => {
    const { current, waiting } = get()
    if (current !== question) return
    const [next = null, ...rest] = waiting
    set({ current: next, waiting: rest })
    question.resolve(isConfirmed)
  },
}))

/** Asks the user, one question after the other. */
export function useAppDialog() {
  const confirm = useAppDialogStore((s) => s.confirm)
  return { confirm }
}

import { Component, type ReactNode } from "react"
import { RefreshCw } from "lucide-react"
import { Button } from "@/components/ui/button"
import i18n from "@/i18n"
import { errorMessage } from "@/lib/api"

interface State {
  /** In an object, because anything can be thrown, `null` too. */
  failure: { error: unknown } | null
}

/** Shows why its children could not be drawn in their place. React itself writes a caught error to the console. */
export class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  state: State = { failure: null }

  static getDerivedStateFromError(error: unknown): State {
    return { failure: { error } }
  }

  render() {
    const { failure } = this.state
    if (!failure) return this.props.children
    return (
      <div role="alert" className="flex h-full flex-col items-center justify-center gap-4 p-6 text-center text-body">
        <div className="max-w-md space-y-1">
          <p className="font-medium">{i18n.t("errors.generic")}</p>
          <p className="wrap-anywhere text-label text-muted-foreground">{errorMessage(failure.error)}</p>
        </div>
        <Button variant="outline" onClick={() => this.setState({ failure: null })}>
          <RefreshCw />
          {i18n.t("common.retry")}
        </Button>
      </div>
    )
  }
}

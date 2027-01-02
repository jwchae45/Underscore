import { Fragment, useEffect, useState, type ComponentType } from "react"
import { useTranslation } from "react-i18next"
import {
  ImageUpscale,
  Languages,
  MoveHorizontal,
  PenLine,
  Redo2,
  Search,
  SpellCheck,
  Square,
  Undo2,
} from "lucide-react"
import { CaptureIcon, ContentsIcon, CropIcon, FormulaBoxIcon, FormulasIcon, HighlightIcon, NoteIcon, TextBoxIcon, ZoomInIcon, ZoomOutIcon } from "@/lib/icons"
import { ModelButton } from "@/components/model-button"
import { FormulaModel } from "@/components/settings/sections/fetched-models"
import { TranslationModel } from "@/components/settings/sections/translation-model"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import { Swatch } from "@/components/ui/swatch"
import { sidebarTools, type WidgetId } from "@/lib/sidebar"
import { useReaderStore, type Tool, MAX_SCALE, MIN_SCALE, PEN_WEIGHTS, ZOOM_STEP } from "@/stores/reader-store"
import { useTranslationStore } from "@/stores/translation-store"
import { isFormulaModelStale, useAppStore, useCanTranslate, useSettings } from "@/stores/app-store"
import { useIsTranslationOffered } from "@/hooks/use-is-translation-offered"
import { isImeComposing } from "@/lib/keyboard"
import { isPaperInverted } from "@/lib/paper-rendering"
import { COLOR_IDS, type Palette, type PageSize } from "@/lib/types"
import { cn } from "@/lib/utils"

interface ToolChoice {
  tool: Tool
  icon: ComponentType<{ className?: string }>
  labelKey: string
}

/** The tools that make what a widget lists. */
const TOOLS: Record<WidgetId, ToolChoice[]> = {
  references: [],
  highlights: [
    { tool: "text", icon: HighlightIcon, labelKey: "tools.text" },
    { tool: "area", icon: Square, labelKey: "tools.area" },
    { tool: "freeform", icon: PenLine, labelKey: "tools.freeform" },
  ],
  captures: [
    { tool: "capture", icon: CaptureIcon, labelKey: "tools.capture" },
    { tool: "crop", icon: CropIcon, labelKey: "tools.crop" },
  ],
  notes: [{ tool: "note", icon: NoteIcon, labelKey: "tools.note" }],
  textboxes: [
    { tool: "textbox", icon: TextBoxIcon, labelKey: "tools.textbox" },
    { tool: "formulabox", icon: FormulaBoxIcon, labelKey: "tools.formulabox" },
  ],
  floats: [],
  formulas: [],
  translation: [],
  models: [],
}

const Divider = () => <span className="mx-1 h-5 w-px bg-border" />

interface NumberFieldProps {
  value: number
  label: string
  className: string
  /** Called with any number that is entered. What is shown afterwards is `value` again. */
  onEnter: (n: number) => void
}

function NumberField({ value, label, className, onEnter }: NumberFieldProps) {
  const [typed, setTyped] = useState<string | null>(null)
  return (
    <input
      value={typed ?? value}
      inputMode="numeric"
      aria-label={label}
      title={label}
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setTyped(e.target.value)}
      onBlur={() => setTyped(null)}
      onKeyDown={(e) => {
        if (isImeComposing(e)) return
        const n = Number(typed?.trim() || NaN)
        if (e.key === "Enter" && !Number.isNaN(n)) onEnter(n)
        if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur()
      }}
      className={cn(
        "h-row-target rounded-md border bg-background px-1 text-center text-body tabular-nums text-foreground outline-none focus:ring-2 focus:ring-ring",
        className,
      )}
    />
  )
}

const NO_PAGES: PageSize[] = []

/** Of its own like the zoom, because both change all the time and the rest of the toolbar does not. */
function PageField() {
  const { t } = useTranslation()
  const pages = useReaderStore((s) => s.paper?.pages ?? NO_PAGES)
  const currentPage = useReaderStore((s) => s.currentPage)
  const jumpTo = useReaderStore((s) => s.jumpTo)

  function goToPage(page: number) {
    if (pages[page - 1]) jumpTo({ page, y: 0 })
  }

  return (
    <div className="flex items-center gap-1 text-body text-muted-foreground">
      <NumberField value={currentPage} label={t("reader.page")} onEnter={goToPage} className="w-14" />
      <span>/ {pages.length}</span>
    </div>
  )
}

function ZoomField() {
  const { t } = useTranslation()
  const scale = useReaderStore((s) => s.scale)
  const setScale = useReaderStore((s) => s.setScale)
  const setFitWanted = useReaderStore((s) => s.setFitWanted)

  function zoom(update: Parameters<typeof setScale>[0]) {
    setFitWanted(false)
    setScale(update)
  }

  return (
    <>
      <IconButton
        disabled={scale <= MIN_SCALE}
        onClick={() => zoom((s) => s / ZOOM_STEP)}
        label={t("reader.zoomOut")}
        shortcut="zoomOut"
      >
        <ZoomOutIcon />
      </IconButton>
      <div className="flex items-center gap-1 text-body text-muted-foreground">
        <NumberField
          value={Math.round(scale * 100)}
          label={t("reader.zoomLevel")}
          onEnter={(percent) => zoom(percent / 100)}
          className="w-14"
        />
        <span>%</span>
      </div>
      <IconButton
        disabled={scale >= MAX_SCALE}
        onClick={() => zoom((s) => s * ZOOM_STEP)}
        label={t("reader.zoomIn")}
        shortcut="zoomIn"
      >
        <ZoomInIcon />
      </IconButton>
    </>
  )
}

export function QuickToolbar({ palette }: { palette: Palette }) {
  const { t } = useTranslation()
  const tool = useReaderStore((s) => s.tool)
  const setTool = useReaderStore((s) => s.setTool)
  const penWeight = useReaderStore((s) => s.penWeight)
  const setPenWeight = useReaderStore((s) => s.setPenWeight)
  const colorId = useReaderStore((s) => s.colorId)
  const setColor = useReaderStore((s) => s.setColor)
  const hasPaper = useReaderStore((s) => s.paper !== null)
  const isScan = useReaderStore((s) => s.scanned.length > 0)
  const canReadFormulas = useAppStore((s) => s.formulaModel?.state === "ready")
  const canTranslate = useCanTranslate()
  const isTranslationOffered = useIsTranslationOffered()
  const isTranslating = useTranslationStore((s) => s.isOn)
  const toggleTranslation = useTranslationStore((s) => s.toggle)
  const isModelStale = useAppStore(isFormulaModelStale)
  const openSettings = useAppStore((s) => s.openSettings)
  const fitWidth = useReaderStore((s) => s.fitWidth)
  const askToFind = useReaderStore((s) => s.askToFind)
  const canUndo = useReaderStore((s) => s.done.length > 0)
  const canRedo = useReaderStore((s) => s.undone.length > 0)
  const undo = useReaderStore((s) => s.undo)
  const redo = useReaderStore((s) => s.redo)
  const contentsOpen = useAppStore((s) => s.contentsOpen)
  const rightPanel = useAppStore((s) => s.rightPanel)
  const setRightPanel = useAppStore((s) => s.setRightPanel)
  const setContentsOpen = useAppStore((s) => s.setContentsOpen)

  const settings = useSettings()
  const invert = isPaperInverted(settings)
  const order = sidebarTools(settings)
    .map(({ id }) => id)
    .filter((panel) => TOOLS[panel].length > 0)

  useEffect(() => {
    if (hasPaper && !isScan && tool === "correction") setTool(null)
  }, [hasPaper, isScan, tool, setTool])

  function take(taken: Tool, panel: WidgetId) {
    // A closed side stays closed, the page would move away from under the pointer.
    if (tool !== taken && rightPanel) setRightPanel(panel)
    setTool(taken)
  }

  return (
    <div className="flex min-h-13 shrink-0 flex-wrap items-center gap-1 border-b bg-background px-2 py-1.5" role="toolbar">
      <IconButton aria-pressed={contentsOpen} onClick={() => setContentsOpen(!contentsOpen)} label={t("sidebar.contents")}>
        <ContentsIcon />
      </IconButton>
      <Divider />
      {order.map((panel, i) => (
        <Fragment key={panel}>
          {i > 0 && (TOOLS[panel].length > 1 || TOOLS[order[i - 1]].length > 1) && <Divider />}
          <div role="group" aria-label={t(`sidebar.${panel}`)} className="flex items-center gap-0.5">
            {TOOLS[panel].map((choice) => (
              <IconButton
                key={choice.tool}
                aria-pressed={tool === choice.tool}
                onClick={() => take(choice.tool, panel)}
                label={t(choice.labelKey)}
              >
                <choice.icon />
              </IconButton>
            ))}
          </div>
        </Fragment>
      ))}
      <Divider />
      <div className="flex items-center">
        {COLOR_IDS.map((id) => (
          <Swatch
            key={id}
            color={palette[id]}
            label={t("tools.color", { n: COLOR_IDS.indexOf(id) + 1 })}
            isChosen={colorId === id}
            // The selection stays for the color.
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => setColor(id)}
          />
        ))}
      </div>
      <Divider />
      <div role="group" className="flex items-center gap-0.5">
        <IconButton disabled={!canUndo} onClick={() => void undo()} label={t("tools.undo")} shortcut="undo">
          <Undo2 />
        </IconButton>
        <IconButton disabled={!canRedo} onClick={() => void redo()} label={t("tools.redo")} shortcut="redo">
          <Redo2 />
        </IconButton>
      </div>
      {tool === "freeform" && (
        <>
          <Divider />
          <div role="radiogroup" aria-label={t("tools.weight")} className="flex items-center">
            {PEN_WEIGHTS.map((weight) => (
              <button
                key={weight}
                type="button"
                role="radio"
                aria-checked={penWeight === weight}
                aria-label={`${weight} pt`}
                title={`${weight} pt`}
                onClick={() => setPenWeight(weight)}
                className="flex size-row-target items-center justify-center rounded-md text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-checked:bg-foreground/12 aria-checked:text-foreground"
              >
                <span className="w-icon rounded-full bg-current" style={{ height: weight }} />
              </button>
            ))}
          </div>
        </>
      )}
      {hasPaper && (
        <div className="ml-auto flex items-center gap-1">
          <IconButton onClick={askToFind} label={t("find.kinds.text")} shortcut="find">
            <Search />
          </IconButton>
          <PageField />
          <Divider />
          <ZoomField />
          <IconButton onClick={fitWidth} label={t("reader.fitWidth")}>
            <MoveHorizontal />
          </IconButton>
          <Divider />
          {(canTranslate || isTranslationOffered) && (
            <ModelButton
              label={t("translation.toggle")}
              isPressed={isTranslating}
              canUse={canTranslate}
              onUse={() => void toggleTranslation()}
              model={
                <>
                  <TranslationModel />
                  <Button variant="ghost" size="sm" className="mt-1" onClick={() => openSettings("models")}>
                    {t("common.openSettings")}
                  </Button>
                </>
              }
            >
              <Languages />
            </ModelButton>
          )}
          <ModelButton
            label={t(isModelStale ? "scans.fetchAgain" : "tools.formula")}
            isPressed={tool === "formula"}
            canUse={canReadFormulas}
            onUse={() => setTool("formula")}
            model={<FormulaModel />}
          >
            <FormulasIcon className={isModelStale ? "text-destructive" : undefined} />
          </ModelButton>
          {isScan && (
            <IconButton aria-pressed={tool === "correction"} onClick={() => setTool("correction")} label={t("tools.correction")}>
              <SpellCheck />
            </IconButton>
          )}
          {invert && (
            <IconButton aria-pressed={tool === "figure"} onClick={() => setTool("figure")} label={t("tools.figure")}>
              <ImageUpscale />
            </IconButton>
          )}
        </div>
      )}
    </div>
  )
}

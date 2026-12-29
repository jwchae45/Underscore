import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import { IconButton } from "@/components/ui/icon-button"
import { GitHubIcon, SiteIcon } from "@/lib/icons"
import type { PaperLinks } from "@/lib/types"

/** To the code and the site of a paper, as far as its authors name them. */
export function PaperLinkButtons({ links: { repository, site }, size, side }: { links: PaperLinks; size?: "row"; side?: "left" }) {
  const { t } = useTranslation()
  const open = (address: string) => void openUrl(address).catch(() => {})
  return (
    <>
      {repository && (
        <IconButton size={size} side={side} label={t("links.repository", { name: repository.replace("https://github.com/", "") })} onClick={() => open(repository)}>
          <GitHubIcon />
        </IconButton>
      )}
      {site && (
        <IconButton size={size} side={side} label={t("links.site", { name: new URL(site).host })} onClick={() => open(site)}>
          <SiteIcon />
        </IconButton>
      )}
    </>
  )
}

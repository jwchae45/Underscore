import { useTranslation } from "react-i18next"

/** Papers are translated into Korean and into nothing else. */
export const useIsTranslationOffered = () => useTranslation().i18n.language === "ko"

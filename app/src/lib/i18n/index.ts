import fr from "./fr.json";
import en from "./en.json";

export type Locale = "fr" | "en";
export type TranslationKey = keyof typeof fr;

const catalogs: Record<Locale, Record<TranslationKey, string>> = {
  fr,
  en,
};

export function t(key: TranslationKey, locale: Locale = "fr"): string {
  return catalogs[locale][key] ?? catalogs.en[key] ?? key;
}

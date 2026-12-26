import type { LocalizationKeys } from './tr'

export { default as tr, trMac } from './tr'
export { default as en, enMac } from './en'

export type LocaleType = 'tr' | 'en'
export type I18NKeys = keyof LocalizationKeys

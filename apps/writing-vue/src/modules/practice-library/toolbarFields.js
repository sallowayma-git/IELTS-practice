import { t } from '../../i18n/index.js'

/** The provider source select shared by the reading and listening libraries. */
export function sourceField(value, set, extra = []) {
  return {
    value, set, empty: 'all', label: t('providers.jiufen.source'), emptyLabel: t('providers.jiufen.all-sources'),
    attrs: { 'data-library-source': '' },
    options: [
      { value: 'local', label: t('providers.jiufen.local-library') },
      { value: 'jiufen', label: t('providers.jiufen.name') },
      ...extra
    ]
  }
}

export function partField(value, set, parts) {
  return {
    value, set, empty: 'all', segmented: true, label: t('providers.jiufen.part-filter'),
    options: ['all', ...parts].map(part => ({
      value: part, label: part === 'all' ? t('history.all') : part, attrs: { 'data-library-part': part }
    }))
  }
}

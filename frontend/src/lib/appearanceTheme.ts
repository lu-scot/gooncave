import { applyTheme } from 'lus-design/helpers/lib/theme';

import { isDark, useAppearanceStore } from '@/stores/appearanceStore';

export const applyAppearance = (): void => {
  const state = useAppearanceStore.getState();
  applyTheme({ accent: state.accent, dark: isDark(state) });
};

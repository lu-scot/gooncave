import { invoke, isTauri } from '@tauri-apps/api/core';
import { isIos } from 'lus-design/helpers/lib/platform';
import { applyTheme } from 'lus-design/helpers/lib/theme';

import { isDark, useAppearanceStore } from '@/stores/appearanceStore';

export const applyAppearance = (): void => {
  const state = useAppearanceStore.getState();
  applyTheme({ accent: state.accent, dark: isDark(state) });
  if (isIos() && isTauri()) {
    void invoke('status_appearance', { mode: state.mode }).catch((error: unknown) =>
      console.error('[developer] Cannot update status bar appearance', error)
    );
  }
};

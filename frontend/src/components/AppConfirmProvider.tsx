import { ConfirmProvider } from 'lus-design/components/confirm-dialog';
import type { ReactNode } from 'react';

import { useShortcuts } from '@/features/shortcuts/useShortcuts';

export function AppConfirmProvider({ children }: { children: ReactNode }) {
  const shortcuts = useShortcuts();
  return <ConfirmProvider shortcuts={shortcuts}>{children}</ConfirmProvider>;
}

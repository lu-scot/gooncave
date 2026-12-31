import { ControlledAppLockScreen } from 'lus-design/features/app-lock/ControlledAppLockScreen';
import { isAndroidApp } from 'lus-design/helpers/lib/platform';

import { lockControls, readLocks, useAppLockStore } from './appLock';

export function AppLockScreen() {
  const state = useAppLockStore();
  return (
    <ControlledAppLockScreen
      controls={lockControls(state)}
      locked={state.locked}
      android={isAndroidApp()}
      checking={state.pendingChecks > 0}
      readLocks={readLocks}
      onUnlocked={() => state.setLocked(false)}
    />
  );
}

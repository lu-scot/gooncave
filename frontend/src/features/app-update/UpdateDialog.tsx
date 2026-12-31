import { ControlledUpdateDialog } from 'lus-design/features/app-update/ControlledUpdateDialog';

import { useUpdateControls } from '@/hooks/appUpdate';

export function UpdateDialog() {
  return <ControlledUpdateDialog {...useUpdateControls()} />;
}

import { FC, ReactNode } from 'react';

import { Export, findModuleExport, sourceOf } from '../module-registry';
import { isControlsListSource } from './controls-list-matcher';

export interface ControlsListProps {
	alignItems?: 'left' | 'right' | 'center';
	spacing?: 'standard' | 'extra';
	children?: ReactNode;
}
/** @component React Components */
export const ControlsList: FC<ControlsListProps> = findModuleExport((e: Export) => isControlsListSource(sourceOf(e)));

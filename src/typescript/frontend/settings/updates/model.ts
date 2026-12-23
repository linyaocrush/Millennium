/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
 *
 * ==================================================
 *
 * Copyright (c) 2026 Project Millennium
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

import type { MillenniumUpdates, PluginUpdateInfo } from '../../types';

export interface UpdateItemType {
	message: string;
	date: string;
	commit: string;
	native: string;
	name: string;
}

export type MillenniumUpdateProgress = {
	statusText: string;
	progress: number;
	isComplete: boolean;
};

export type InstallerProgress = {
	statusText: string;
	progress: number;
};

export type UpdateContextProviderState = {
	millenniumUpdates?: MillenniumUpdates;
	updateErrorMessage: string;
	isUpdatingMillennium: boolean;
	setMillenniumUpdating: (newState: boolean) => void;
	millenniumUpdateProgress: MillenniumUpdateProgress;
	setMillenniumUpdateProgress: (progress: MillenniumUpdateProgress) => void;
	updatingThemes: Record<string, boolean>;
	setUpdatingTheme: (key: string, updating: boolean) => void;
	updatingPlugins: Record<string, boolean>;
	setUpdatingPlugin: (key: string, updating: boolean) => void;
	themeProgress: Record<string, InstallerProgress | null>;
	setThemeProgress: (key: string, progress: InstallerProgress | null) => void;
	pluginProgress: Record<string, InstallerProgress | null>;
	setPluginProgress: (key: string, progress: InstallerProgress | null) => void;
	isAnyUpdating: () => boolean;
	hasAnyUpdates: () => boolean;
	themeUpdates: Array<UpdateItemType> | null;
	pluginUpdates: PluginUpdateInfo[] | null;
	hasReceivedUpdates: boolean;
	hasUpdateError: boolean;
	fetchAvailableUpdates: (force?: boolean) => Promise<boolean>;
};

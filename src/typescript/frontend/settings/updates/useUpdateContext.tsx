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

import React, { createContext, useContext } from 'react';
import type { MillenniumUpdateProgress, UpdateContextProviderState } from './model';
import * as store from './updateStore';
import { locale } from '../../utils/localization-manager';

type UpdateContextProviderProps = {
	children: React.ReactNode;
};

const UpdateContext = createContext<UpdateContextProviderState | null>(null);

export class UpdateContextProvider extends React.Component<UpdateContextProviderProps, Partial<UpdateContextProviderState>> {
	constructor(props: UpdateContextProviderProps) {
		super(props);
		this.state = {
			...store.readOperations(),
			isUpdatingMillennium: false,
			millenniumUpdateProgress: { statusText: locale.strStartingUpdater, progress: 0, isComplete: false },
			themeUpdates: null,
			pluginUpdates: null,
			hasReceivedUpdates: false,
			hasUpdateError: false,
		};
	}

	private unsubscribe?: () => void;
	private syncFromOpState = () => this.setState(store.readUpdates());

	setMillenniumUpdating = (newState: boolean) => {
		return this.setState({ isUpdatingMillennium: newState });
	};

	setMillenniumUpdateProgress = (progress: MillenniumUpdateProgress) => {
		return this.setState({ millenniumUpdateProgress: progress });
	};

	componentDidMount() {
		this.unsubscribe = store.subscribe(this.syncFromOpState);
		this.syncFromOpState();
		store.fetchAvailableUpdates();
	}

	componentWillUnmount() {
		this.unsubscribe?.();
	}

	hasAnyUpdates = () => {
		const { themeUpdates, pluginUpdates } = this.state;

		const hasThemeUpdates = (themeUpdates?.length ?? 0) > 0;
		const hasPluginUpdates = pluginUpdates?.some((update) => update?.hasUpdate) ?? false;
		const hasMillenniumUpdate = Boolean(this.state.millenniumUpdates?.hasUpdate);

		const hasAnyUpdate = hasThemeUpdates || hasPluginUpdates || hasMillenniumUpdate;
		return hasAnyUpdate;
	};

	render() {
		const { updatingThemes, updatingPlugins } = this.state;

		return (
			<UpdateContext.Provider
				value={{
					millenniumUpdates: this.state.millenniumUpdates,
					updateErrorMessage: this.state.updateErrorMessage ?? '',
					updatingThemes: updatingThemes ?? {},
					updatingPlugins: updatingPlugins ?? {},
					themeUpdates: this.state.themeUpdates ?? null,
					pluginUpdates: this.state.pluginUpdates ?? null,
					isUpdatingMillennium: this.state.isUpdatingMillennium ?? false,
					millenniumUpdateProgress: this.state.millenniumUpdateProgress ?? { statusText: '', progress: 0, isComplete: false },
					themeProgress: this.state.themeProgress ?? {},
					pluginProgress: this.state.pluginProgress ?? {},
					hasReceivedUpdates: this.state.hasReceivedUpdates ?? false,
					hasUpdateError: this.state.hasUpdateError ?? false,
					setUpdatingTheme: store.setUpdatingTheme,
					setUpdatingPlugin: store.setUpdatingPlugin,
					setMillenniumUpdating: this.setMillenniumUpdating,
					setMillenniumUpdateProgress: this.setMillenniumUpdateProgress,
					setThemeProgress: store.setThemeProgress,
					setPluginProgress: store.setPluginProgress,
					isAnyUpdating: store.isAnyUpdating,
					hasAnyUpdates: this.hasAnyUpdates,
					fetchAvailableUpdates: store.fetchAvailableUpdates,
				}}
			>
				{this.props.children}
			</UpdateContext.Provider>
		);
	}
}
export const useUpdateContext = () => {
	const context = useContext(UpdateContext);
	if (!context) throw new Error('Millennium: useUpdateContext must be used inside UpdateContextProvider');
	return context;
};

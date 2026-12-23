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

import type { IProgressProps } from '../types';

/**
 * Per-operation progress listeners for installer events dispatched from C++.
 * Each concurrent install/update operation is identified by a unique opId.
 * opId=0 is reserved for Millennium's own self-updater.
 */
const _progressListeners = new Map<number, (event: IProgressProps) => void>();
const _pendingEvents = new Map<number, IProgressProps>();

export function registerInstallerProgressListener(opId: number, listener: (event: IProgressProps) => void) {
	_progressListeners.set(opId, listener);
	// Drain any event that arrived before the listener was registered.
	const pending = _pendingEvents.get(opId);
	if (pending) {
		listener(pending);
		_pendingEvents.delete(opId);
	}
}

export function unregisterInstallerProgressListener(opId: number) {
	_progressListeners.delete(opId);
	_pendingEvents.delete(opId);
}

export function waitForInstallerComplete(opId: number, onProgress: (event: IProgressProps) => void, timeout = 120_000): Promise<boolean> {
	return new Promise((resolve, reject) => {
		if (!Number.isSafeInteger(opId) || opId < 0 || _progressListeners.has(opId)) return reject(new Error('UPDATE_INVALID_OPERATION'));
		let timer: ReturnType<typeof setTimeout>;
		const cleanup = () => {
			clearTimeout(timer);
			unregisterInstallerProgressListener(opId);
		};
		const reset = () => {
			clearTimeout(timer);
			timer = setTimeout(() => {
				cleanup();
				reject(new Error('UPDATE_PROGRESS_TIMEOUT'));
			}, timeout);
		};
		reset();
		registerInstallerProgressListener(opId, (event) => {
			try {
				onProgress(event);
			} catch (error) {
				console.error(error);
			}
			if (event.isComplete) {
				cleanup();
				resolve(event.success ?? true);
			} else reset();
		});
	});
}

export function InstallerMessageEmitter(status: string, progress: number, isComplete: boolean, success: boolean = true, opId: number = 0) {
	try {
		const event: IProgressProps = { progress, status, isComplete, success, opId };
		const listener = _progressListeners.get(opId);
		if (listener) {
			listener(event);
		} else {
			// Buffer the latest event so it can be replayed once a listener registers.
			_pendingEvents.set(opId, event);
			if (_pendingEvents.size > 256) _pendingEvents.delete(_pendingEvents.keys().next().value!);
		}
	} catch (error) {
		console.error('Failed to emit installer progress:', error);
	}
}

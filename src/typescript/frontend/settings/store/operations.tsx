import { IconsModule, Navigation, toaster } from '@steambrew/sdk';
import { waitForInstallerComplete } from '../../utils/installer-progress';
import { formatString, locale } from '../../utils/localization-manager';
import { settingsManager } from '../../utils/settings-manager';

const monitored = new Map<number, { callbacks: Set<() => void>; complete: boolean }>();
const COMPLETED_KEY = 'millennium-store-completed-operations';

function alreadyCompleted(opId: number): boolean {
	try {
		const stored: unknown = JSON.parse(sessionStorage.getItem(COMPLETED_KEY) || '[]');
		const ids = Array.isArray(stored) ? stored.filter((value): value is number => Number.isSafeInteger(value)) : [];
		if (ids.includes(opId)) return true;
		sessionStorage.setItem(COMPLETED_KEY, JSON.stringify([...ids.slice(-127), opId]));
	} catch {
		// In-memory deduplication still applies when browser storage is unavailable.
	}
	return false;
}

/** The subscription survives leaving the store tab while an installation finishes. */
export function monitorStoreOperation(opId: number, name: string, update: boolean, onSettled: () => void) {
	const existing = monitored.get(opId);
	if (existing) {
		if (existing.complete) onSettled();
		else existing.callbacks.add(onSettled);
		return;
	}
	const operation = { callbacks: new Set([onSettled]), complete: false };
	monitored.set(opId, operation);
	void waitForInstallerComplete(opId, () => {}, 600_000)
		.then(async (success) => {
			if (!success || alreadyCompleted(opId)) return;
			try {
				await settingsManager.whenReady();
				if (settingsManager.getConfig().general.storeInstallNotifications !== false) {
					toaster.toast({
						title: update ? locale.storeUpdateComplete : locale.storeInstallComplete,
						body: formatString(update ? locale.storeUpdatedBody : locale.storeInstalledBody, name),
						logo: <IconsModule.Download />,
						onClick: () => Navigation.Navigate('/millennium/settings/store'),
					});
				}
			} catch {
				// A failed toast must not prevent a successfully updated package from reloading.
			}
			if (update) SteamClient.Browser.RestartJSContext();
		})
		.catch(() => {
			// The persistent backend operation remains visible when a progress subscription times out.
		})
		.finally(() => {
			operation.complete = true;
			const callbacks = [...operation.callbacks];
			operation.callbacks.clear();
			for (const callback of callbacks) callback();
		});
}

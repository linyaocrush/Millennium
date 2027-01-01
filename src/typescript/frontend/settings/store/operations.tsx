import { IconsModule, Navigation, toaster } from '@steambrew/sdk';
import { waitForInstallerComplete } from '../../utils/installer-progress';
import { formatString, locale } from '../../utils/localization-manager';
import { settingsManager } from '../../utils/settings-manager';

const monitored = new Set<number>();

/** The subscription survives leaving the store tab while an installation finishes. */
export function monitorStoreOperation(opId: number, name: string, update: boolean, onSettled: () => void) {
	if (monitored.has(opId)) return;
	monitored.add(opId);
	void waitForInstallerComplete(opId, () => {}, 600_000).then(async (success) => {
		if (!success) return;
		if ((await settingsManager.whenReady()).general.storeInstallNotifications !== false) {
			toaster.toast({
				title: update ? locale.storeUpdateComplete : locale.storeInstallComplete,
				body: formatString(update ? locale.storeUpdatedBody : locale.storeInstalledBody, name),
				logo: <IconsModule.Download />,
				onClick: () => Navigation.Navigate('/millennium/settings/store'),
			});
		}
		if (update) SteamClient.Browser.RestartJSContext();
	}).catch(() => {
		// The persistent backend operation remains visible when a progress subscription times out.
	}).finally(onSettled);
}

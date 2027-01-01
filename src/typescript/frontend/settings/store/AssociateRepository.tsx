import { useState } from 'react';
import { ConfirmModal, pluginSelf, showModal, TextField, type ShowModalResult } from '@steambrew/sdk';
import { locale } from '../../utils/localization-manager';
import type { StoreInstalled } from './types';

function AssociateRepository({ installed, onSave, closeModal }: { installed: StoreInstalled; onSave: (input: string) => void; closeModal: () => void }) {
	const [input, setInput] = useState(installed.owner && installed.repo ? `${installed.owner}/${installed.repo}` : '');
	return (
		<ConfirmModal
			strTitle={locale.storeAssociate}
			strDescription={locale.storeAssociateDescription}
			strOKButtonText={locale.storeAssociate}
			strCancelButtonText={locale.strNeverMind}
			bOKDisabled={!input.trim()}
			onOK={() => {
				if (!input.trim()) return;
				closeModal();
				onSave(input.trim());
			}}
			onCancel={closeModal}
			closeModal={closeModal}
			onEscKeypress={closeModal}
		>
			<TextField
				label={locale.storeGithubRepository}
				placeholder={locale.storeGithubPlaceholder}
				focusOnMount
				value={input}
				onChange={(event) => setInput(event.target.value)}
				maxLength={250}
			/>
		</ConfirmModal>
	);
}

export function showAssociateRepository(installed: StoreInstalled, onSave: (input: string) => void) {
	let modal: ShowModalResult;
	const closeModal = () => modal?.Close();
	modal = showModal(<AssociateRepository installed={installed} onSave={onSave} closeModal={closeModal} />, pluginSelf.mainWindow, { bNeverPopOut: true });
	return modal;
}

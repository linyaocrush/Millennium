import { afterAll, beforeEach, expect, mock, test } from 'bun:test';
import { createElement, type ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { ConfirmModalProps, TextFieldProps } from '@steambrew/sdk';
import type { StoreInstalled } from '../../frontend/settings/store/types';

let content: ReactNode;
let confirmation: ConfirmModalProps;
let input: TextFieldProps;
const close = mock(() => {});
const previousSteamClient = (globalThis as any).SteamClient;
(globalThis as any).SteamClient = {
	...previousSteamClient,
	Settings: { ...previousSteamClient?.Settings, GetCurrentLanguage: async () => 'english' },
};
afterAll(() => {
	(globalThis as any).SteamClient = previousSteamClient;
});

mock.module('@steambrew/sdk', async () => ({
	...(await import('../harness/client-shim')),
	...(await import('../../sdk/src/sharedjscontext/logger')),
	pluginSelf: { mainWindow: window },
	ConfirmModal: (props: ConfirmModalProps) => {
		confirmation = props;
		return createElement('section', null, props.children);
	},
	TextField: (props: TextFieldProps) => {
		input = props;
		return null;
	},
	showModal: (element: ReactNode) => {
		content = element;
		return { Close: close };
	},
}));

const { showAssociateRepository } = await import('../../frontend/settings/store/AssociateRepository');
const installed: StoreInstalled = { kind: 'plugin', localName: 'example', name: 'Example', owner: 'owner', repo: 'example', pluginName: 'example', enabled: false };

beforeEach(() => close.mockClear());

for (const action of ['onCancel', 'closeModal', 'onEscKeypress'] as const) {
	test(`repository dialog ${action} closes the actual modal without associating a repository`, () => {
		const save = mock(() => {});
		showAssociateRepository(installed, save);
		renderToStaticMarkup(content);
		expect(confirmation[action]).toBeFunction();
		confirmation[action]!();
		expect(close).toHaveBeenCalledTimes(1);
		expect(save).not.toHaveBeenCalled();
	});
}

test('repository confirmation closes the modal and submits the native text field value', () => {
	const save = mock(() => {});
	showAssociateRepository(installed, save);
	renderToStaticMarkup(content);
	expect(input).toMatchObject({ value: 'owner/example', focusOnMount: true, maxLength: 250 });
	expect(confirmation.bOKDisabled).toBe(false);
	confirmation.onOK!();
	expect(close).toHaveBeenCalledTimes(1);
	expect(save).toHaveBeenCalledWith('owner/example');
});

test('an empty repository cannot confirm or close the dialog as a successful submission', () => {
	const save = mock(() => {});
	showAssociateRepository({ ...installed, owner: '', repo: '' }, save);
	renderToStaticMarkup(content);
	expect(confirmation.bOKDisabled).toBe(true);
	confirmation.onOK!();
	expect(save).not.toHaveBeenCalled();
	expect(close).not.toHaveBeenCalled();
});

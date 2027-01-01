import { expect, test } from 'bun:test';

import { isControlsListSource } from '../../sdk/src/sharedjscontext/components/controls-list-matcher';

const esmList =
	'function list(e){let t=e.alignItems??"left",n=e.spacing??"standard",r=e.itemMaxSize??"gamepad";' +
	'return jsx(Panel,{className:classes(base,t==="left"&&left,n==="standard"&&standard,r==="desktop"&&desktop),' +
	'navEntryPreferPosition:Navigation.PREFERRED_CHILD,children:React.Children.map(e.children,e=>e&&jsx("div",{className:child,children:e}))})}';

test('ControlsList retains the legacy CSS module signature', () => {
	expect(
		isControlsListSource(
			'function list(e){return h(Panel,{className:styles().ControlsListOuterPanel},h("div",{className:styles().ControlsListChild},e.children))}',
		),
	).toBe(true);
	expect(isControlsListSource('function child(e){return h("div",{className:styles().ControlsListChild},e.children)}')).toBe(false);
});

test('ControlsList recognizes the ESM native list after CSS names are inlined', () => {
	expect(isControlsListSource(esmList)).toBe(true);
	expect(isControlsListSource(esmList.replaceAll('??', ' ?? '))).toBe(true);
	expect(isControlsListSource(esmList.replaceAll('"', "'"))).toBe(true);
});

test('ControlsList rejects wrappers and similar layouts without its native behavior', () => {
	expect(
		isControlsListSource(
			'function field(e){let{children:t,alignItems:n,spacing:r,itemMaxSize:i,fullWidth:a,...o}=e;' +
				'return jsx(Field,{...o,children:jsx(list,{children:t,alignItems:n,spacing:r,itemMaxSize:i,fullWidth:a})})}',
		),
	).toBe(false);
	for (const marker of ['.alignItems', '.spacing', '.itemMaxSize', 'navEntryPreferPosition:', '.PREFERRED_CHILD', '.Children.map(']) {
		expect(isControlsListSource(esmList.replace(marker, 'unrelated'))).toBe(false);
	}
	expect(isControlsListSource('')).toBe(false);
});

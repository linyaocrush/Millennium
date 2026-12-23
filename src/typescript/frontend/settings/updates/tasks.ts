export class UpdateFailure extends Error {
	constructor(
		readonly code: string,
		readonly module: 'core' | 'plugin' | 'theme',
		readonly details?: unknown,
		readonly recoverable = true,
	) {
		super(code);
	}
}

// Only coalesce adjacent identical requests: A -> B -> A must publish the final A.
export function latestRequest<K, T>(load: (key: K) => Promise<T>, publish: (result: T) => void, fail: (error: unknown) => void) {
	let current: { key: K; promise: Promise<void> } | undefined;
	return (key: K) => {
		if (current && current.key === key) return current.promise;
		const promise: Promise<void> = Promise.resolve()
			.then(() => load(key))
			.then((result) => {
				if (current?.promise === promise) publish(result);
			})
			.catch((error) => {
				if (current?.promise === promise) fail(error);
			})
			.finally(() => {
				if (current?.promise === promise) current = undefined;
			});
		current = { key, promise };
		return promise;
	};
}

export type PluginTask = {
	name: string;
	label: string;
	install: () => Promise<boolean>;
	finish: (success: boolean) => void;
};

export async function runPluginTasks(
	tasks: PluginTask[],
	enabled: Set<string>,
	stop: (name: string) => Promise<void>,
	restore: (names: string[], failed: string[]) => Promise<void>,
	report: (error: UpdateFailure) => void = console.error,
) {
	const stopped = new Set<string>();
	const failures = new Set<string>();
	try {
		for (const task of tasks) {
			let success = false;
			try {
				if (enabled.has(task.name)) {
					// A lost reply can still mean that the host stopped this plugin.
					stopped.add(task.name);
					await stop(task.name);
				}
				success = await task.install();
			} catch (error) {
				report(new UpdateFailure('UPDATE_INSTALL_FAILED', 'plugin', error));
			}
			if (!success) failures.add(task.label);
			task.finish(success);
		}
	} finally {
		if (stopped.size) {
			try {
				await restore([...stopped], [...failures]);
			} catch (error) {
				report(new UpdateFailure('UPDATE_RESTORE_FAILED', 'plugin', error));
				for (const task of tasks) if (stopped.has(task.name)) failures.add(task.label);
			}
		}
	}
	return [...failures];
}

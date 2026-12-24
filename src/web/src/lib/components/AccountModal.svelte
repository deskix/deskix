<script lang="ts">
	import { changePassword, logoutAll } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';

	interface Props {
		open: boolean;
		username: string;
		onClose: () => void;
		onLoggedOutAll: () => void;
	}

	let { open, username, onClose, onLoggedOutAll }: Props = $props();

	let currentPassword = $state('');
	let newPassword = $state('');
	let confirmPassword = $state('');
	let saving = $state(false);
	let revoking = $state(false);
	let errorMsg = $state<string | null>(null);
	let noticeMsg = $state<string | null>(null);

	$effect(() => {
		if (open) {
			currentPassword = '';
			newPassword = '';
			confirmPassword = '';
			errorMsg = null;
			noticeMsg = null;
		}
	});

	async function handlePasswordSubmit(e: Event) {
		e.preventDefault();
		errorMsg = null;
		noticeMsg = null;
		if (newPassword.length < 8) {
			errorMsg = 'New password must be at least 8 characters.';
			return;
		}
		if (newPassword !== confirmPassword) {
			errorMsg = 'New passwords do not match.';
			return;
		}
		saving = true;
		try {
			await changePassword(currentPassword, newPassword);
			currentPassword = '';
			newPassword = '';
			confirmPassword = '';
			noticeMsg = 'Password updated. Other sessions revoked.';
		} catch (err) {
			errorMsg = err instanceof Error ? err.message : 'Password update failed.';
		} finally {
			saving = false;
		}
	}

	async function handleRevokeAll() {
		if (!confirm('Sign out all active sessions including this browser?')) return;
		revoking = true;
		errorMsg = null;
		try {
			await logoutAll();
			onClose();
			onLoggedOutAll();
		} catch (err) {
			errorMsg = err instanceof Error ? err.message : 'Failed to revoke sessions.';
		} finally {
			revoking = false;
		}
	}
</script>

{#if open}
	<!-- svelte-ignore a11y_click_events_have_key_events -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="fixed inset-0 z-50 flex items-center justify-center bg-black/80 px-4"
		onclick={(e) => {
			if (e.target === e.currentTarget) onClose();
		}}
	>
		<div
			class="w-full max-w-md border bg-[#050505]"
			role="dialog"
			aria-modal="true"
			aria-label="Account"
			tabindex="-1"
		>
			<div class="flex items-center justify-between border-b bg-black px-4 py-3">
				<div>
					<h2 class="text-sm font-semibold">Account</h2>
					<div class="font-mono text-[11px] text-muted-foreground">{username}</div>
				</div>
				<Button variant="ghost" size="xs" onclick={onClose}>Close</Button>
			</div>

			<div class="space-y-4 p-4">
				{#if errorMsg}
					<div class="border border-destructive/40 px-3 py-2 text-xs text-destructive">
						{errorMsg}
					</div>
				{/if}
				{#if noticeMsg}
					<div class="border border-emerald-500/40 px-3 py-2 text-xs text-emerald-500">
						{noticeMsg}
					</div>
				{/if}

				<form class="space-y-3" onsubmit={handlePasswordSubmit}>
					<div class="text-[11px] uppercase tracking-wider text-muted-foreground">
						Change Password
					</div>

					<label class="block space-y-1">
						<span class="text-[11px] text-muted-foreground">Current Password</span>
						<input
							type="password"
							bind:value={currentPassword}
							autocomplete="current-password"
							required
							class="h-8 w-full border bg-black px-2.5 text-xs outline-none focus:border-ring"
						/>
					</label>

					<label class="block space-y-1">
						<span class="text-[11px] text-muted-foreground">New Password</span>
						<input
							type="password"
							bind:value={newPassword}
							autocomplete="new-password"
							required
							minlength="8"
							class="h-8 w-full border bg-black px-2.5 text-xs outline-none focus:border-ring"
						/>
					</label>

					<label class="block space-y-1">
						<span class="text-[11px] text-muted-foreground">Confirm Password</span>
						<input
							type="password"
							bind:value={confirmPassword}
							autocomplete="new-password"
							required
							minlength="8"
							class="h-8 w-full border bg-black px-2.5 text-xs outline-none focus:border-ring"
						/>
					</label>

					<div class="flex justify-end">
						<Button type="submit" size="sm" disabled={saving}>
							{saving ? 'Saving...' : 'Update Password'}
						</Button>
					</div>
				</form>

				<div class="flex items-center justify-between border-t pt-4">
					<span class="text-xs text-muted-foreground">Sessions</span>
					<Button
						variant="outline"
						size="xs"
						class="text-muted-foreground hover:text-destructive"
						disabled={revoking}
						onclick={handleRevokeAll}
					>
						{revoking ? 'Revoking...' : 'Revoke All Sessions'}
					</Button>
				</div>
			</div>
		</div>
	</div>
{/if}

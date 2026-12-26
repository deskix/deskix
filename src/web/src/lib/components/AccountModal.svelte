<script lang="ts">
	import { changePassword, logoutAll } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import UserIcon from 'phosphor-svelte/lib/UserIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';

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
		class="fixed inset-0 z-50 flex items-center justify-center bg-[#04060a]/80 px-4"
		onclick={(e) => {
			if (e.target === e.currentTarget) onClose();
		}}
	>
		<div
			class="w-full max-w-md overflow-hidden rounded-[4px] border border-[#2c394d] bg-[#141923]"
			role="dialog"
			aria-modal="true"
			aria-label="Account"
			tabindex="-1"
		>
			<div class="flex items-center justify-between border-b border-[#202938] bg-[#0f131a] px-5 py-3">
				<div>
					<div class="flex items-center gap-2">
						<UserIcon size={15} class="text-[#7ebae4]" />
						<h2 class="font-sans text-sm font-semibold text-[#eaf0f6]">Account</h2>
					</div>
					<div class="mt-0.5 font-mono text-[11px] text-[#8392a5]">{username}</div>
				</div>
				<Button variant="ghost" size="icon-xs" onclick={onClose} aria-label="Close">
					<XIcon size={14} />
				</Button>
			</div>

			<div class="space-y-4 p-5">
				{#if errorMsg}
					<div class="rounded-[3px] border border-[#59262c] bg-[#221114] px-3 py-2 text-xs text-[#df5a5a]">
						{errorMsg}
					</div>
				{/if}
				{#if noticeMsg}
					<div class="rounded-[3px] border border-[#1f4b37] bg-[#0c1f17] px-3 py-2 text-xs text-[#38b27a]">
						{noticeMsg}
					</div>
				{/if}

				<form class="space-y-3" onsubmit={handlePasswordSubmit}>
					<div class="text-xs font-medium text-[#eaf0f6]">Change password</div>

					<label class="block space-y-1">
						<span class="block text-[11px] text-[#8392a5]">Current password</span>
						<input
							type="password"
							bind:value={currentPassword}
							autocomplete="current-password"
							required
							class="h-8 w-full rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none focus:border-[#7ebae4]"
						/>
					</label>

					<label class="block space-y-1">
						<span class="block text-[11px] text-[#8392a5]">New password</span>
						<input
							type="password"
							bind:value={newPassword}
							autocomplete="new-password"
							required
							minlength="8"
							class="h-8 w-full rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none focus:border-[#7ebae4]"
						/>
					</label>

					<label class="block space-y-1">
						<span class="block text-[11px] text-[#8392a5]">Confirm password</span>
						<input
							type="password"
							bind:value={confirmPassword}
							autocomplete="new-password"
							required
							minlength="8"
							class="h-8 w-full rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none focus:border-[#7ebae4]"
						/>
					</label>

					<div class="flex justify-end">
						<Button type="submit" size="sm" disabled={saving}>
							{saving ? 'Saving...' : 'Update password'}
						</Button>
					</div>
				</form>

				<div class="flex items-center justify-between border-t border-[#202938] pt-4">
					<span class="text-xs text-[#8392a5]">Sessions</span>
					<Button
						variant="destructive"
						size="xs"
						disabled={revoking}
						onclick={handleRevokeAll}
					>
						{revoking ? 'Revoking...' : 'Revoke all sessions'}
					</Button>
				</div>
			</div>
		</div>
	</div>
{/if}

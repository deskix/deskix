<script lang="ts">
	import { onMount } from 'svelte';
	import { Badge } from '$lib/components/ui/badge';
	import { Button } from '$lib/components/ui/button';
	import * as Card from '$lib/components/ui/card';

	let serverStatus = $state('Checking...');
	let serverVersion = $state('-');

	async function checkHealth() {
		try {
			const res = await fetch('/api/health');
			const data = await res.json();
			serverStatus = data.status;
			serverVersion = data.version;
		} catch {
			serverStatus = 'unreachable';
		}
	}

	onMount(() => {
		checkHealth();
	});
</script>

<main class="min-h-screen bg-background text-foreground flex items-center justify-center p-6">
	<Card.Root class="w-full max-w-md">
		<Card.Header>
			<div class="flex items-center justify-between">
				<Card.Title class="text-2xl font-bold tracking-tight">Deskix</Card.Title>
				<Badge variant={serverStatus === 'ok' ? 'default' : 'destructive'}>
					{serverStatus}
				</Badge>
			</div>
			<Card.Description>
				Zero-drift Linux workstation & fleet control plane
			</Card.Description>
		</Card.Header>
		<Card.Content class="space-y-2 text-sm text-muted-foreground">
			<p>Control Plane Version: <span class="font-mono text-foreground">{serverVersion}</span></p>
			<p>Managed Nodes: <span class="font-mono text-foreground">0</span></p>
		</Card.Content>
		<Card.Footer>
			<Button onclick={checkHealth} class="w-full">Ping Control Plane</Button>
		</Card.Footer>
	</Card.Root>
</main>

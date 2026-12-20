<script setup lang="ts">
import { ref, watch } from 'vue';
import { Head, Link, useForm } from '@inertiajs/vue3';
import { CircleAlert, Crown, UserPlus, UserX } from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Select from '@/components/ui/Select.vue';
import Table from '@/components/ui/Table.vue';
import type { SelectOption } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type { AccountRole, OrganizationMemberDto, OrganizationMembersPageProps } from '@/types/pages';

const props = defineProps<OrganizationMembersPageProps>();
const { t, formatDate } = useI18n();

const roleDrafts = ref<Record<string, string>>(
  Object.fromEntries(props.members.map((member) => [member.id, member.role])),
);

watch(
  () => props.members,
  (members) => {
    roleDrafts.value = Object.fromEntries(members.map((member) => [member.id, member.role]));
  },
);

const roleForm = useForm({ role: '' });
const removeForm = useForm({});
const removeOpen = ref(false);
const removeTarget = ref<OrganizationMemberDto | null>(null);

function roleLabel(role: AccountRole): string {
  const key = `org.role.${role}`;
  const label = t(key);
  return label === key ? role : label;
}

function roleOptions(): SelectOption[] {
  return props.availableRoles.map((role) => ({ value: role, label: roleLabel(role) }));
}

function changeRole(member: OrganizationMemberDto, role: string | undefined): void {
  if (role === undefined) {
    return;
  }
  const previous = roleDrafts.value[member.id] ?? member.role;
  if (role === previous) {
    return;
  }
  roleDrafts.value = { ...roleDrafts.value, [member.id]: role };
  roleForm.role = role;
  roleForm.patch(`/organizations/members/${encodeURIComponent(member.id)}`, {
    preserveScroll: true,
    onError: () => {
      roleDrafts.value = { ...roleDrafts.value, [member.id]: previous };
    },
  });
}

function askRemove(member: OrganizationMemberDto): void {
  removeTarget.value = member;
  removeOpen.value = true;
}

function confirmRemove(): void {
  const target = removeTarget.value;
  if (!target) {
    return;
  }
  removeForm.delete(`/organizations/members/${encodeURIComponent(target.id)}`, {
    preserveScroll: true,
    onSuccess: () => {
      removeOpen.value = false;
      removeTarget.value = null;
    },
  });
}
</script>

<template>
  <AppLayout>
    <Head :title="t('org.members.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('org.members.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('org.members.description') }}</p>
        </div>

        <Link
          v-if="props.canInvite"
          href="/organizations/invitations"
          class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md border border-input bg-background px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <UserPlus class="size-4" aria-hidden="true" />
          {{ t('nav.invitations') }}
        </Link>
      </header>

      <Alert v-if="props.status" variant="info" role="status">
        <CircleAlert class="mt-0.5 size-5 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ props.account.name }}</CardTitle>
          <CardDescription>
            {{ t('org.members.description') }}
            <span class="ms-1 tabular-nums">{{ props.members.length }}</span>
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-3">
          <p v-if="roleForm.hasErrors" class="text-sm font-medium text-destructive" role="alert">
            The member role could not be updated. Try again.
          </p>

          <p v-if="props.members.length === 0" class="text-sm text-muted-foreground">
            {{ t('common.empty') }}
          </p>

          <Table v-else caption="Organization members">
            <thead>
              <tr>
                <th scope="col">{{ t('auth.name') }}</th>
                <th scope="col">{{ t('auth.email') }}</th>
                <th scope="col">Role</th>
                <th scope="col">Joined</th>
                <th scope="col"><span class="sr-only">Actions</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="member in props.members" :key="member.id">
                <td class="font-medium">
                  <span class="flex flex-wrap items-center gap-2">
                    {{ member.name }}
                    <Badge v-if="member.isOwner" variant="secondary">
                      <Crown class="size-3.5 shrink-0" aria-hidden="true" />
                      {{ roleLabel('owner') }}
                    </Badge>
                  </span>
                </td>
                <td class="text-muted-foreground">{{ member.email }}</td>
                <td>
                  <Select
                    v-if="props.canUpdateRole && !member.isOwner"
                    :id="`member-role-${member.id}`"
                    :model-value="roleDrafts[member.id] ?? member.role"
                    :options="roleOptions()"
                    :aria-label="`Role for ${member.name}`"
                    :disabled="roleForm.processing"
                    class="min-w-36"
                    @update:model-value="(value: string | undefined) => changeRole(member, value)"
                  />
                  <span v-else class="text-sm">
                    {{ roleLabel(member.role) }}
                  </span>
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(member.joinedAt) || '—' }}
                </td>
                <td class="text-end">
                  <Button
                    v-if="props.canRemoveMember && !member.isOwner"
                    variant="ghost"
                    size="sm"
                    @click="askRemove(member)"
                  >
                    <UserX class="size-4" aria-hidden="true" />
                    Remove
                    <span class="sr-only">{{ member.name }}</span>
                  </Button>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="removeOpen"
        title="Remove member"
        description="The member loses access to this organization immediately."
      >
        <p class="text-sm text-muted-foreground">
          <template v-if="removeTarget">
            Remove {{ removeTarget.name }} ({{ removeTarget.email }}) from
            {{ props.account.name }}?
          </template>
        </p>
        <p
          v-if="removeForm.hasErrors"
          class="text-sm font-medium text-destructive"
          role="alert"
        >
          The member could not be removed. Try again.
        </p>
        <template #footer>
          <Button variant="outline" @click="removeOpen = false">{{ t('common.cancel') }}</Button>
          <Button variant="destructive" :disabled="removeForm.processing" @click="confirmRemove">
            Remove
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>

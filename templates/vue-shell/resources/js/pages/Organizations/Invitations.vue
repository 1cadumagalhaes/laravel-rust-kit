<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, useForm } from '@inertiajs/vue3';
import {
  Ban,
  CircleCheck,
  Clock,
  Mail,
  ShieldQuestion,
  XCircle,
} from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import Table from '@/components/ui/Table.vue';
import type { SelectOption } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type { AccountRole, InvitationDto, MembersPageProps } from '@/types/tenancy';

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';
type InvitationStatus = 'pending' | 'accepted' | 'revoked' | 'expired';

interface StatusAppearance {
  icon: Component;
  variant: BadgeVariant;
  label: string;
}

const STATUS_APPEARANCE: Record<InvitationStatus, StatusAppearance> = {
  pending: { icon: Clock, variant: 'warning', label: 'Pending' },
  accepted: { icon: CircleCheck, variant: 'success', label: 'Accepted' },
  revoked: { icon: Ban, variant: 'outline', label: 'Revoked' },
  expired: { icon: XCircle, variant: 'destructive', label: 'Expired' },
};

/* Owner is never offered: an invitation cannot grant ownership. */
const INVITABLE_ROLES: AccountRole[] = ['admin', 'member'];

const props = defineProps<MembersPageProps>();
const { t, formatDate } = useI18n();

const inviteForm = useForm({ email: '', role: INVITABLE_ROLES[1] ?? 'member' });
const revokeForm = useForm({});
const revokeOpen = ref(false);
const revokeTarget = ref<InvitationDto | null>(null);

function invitationStatus(invitation: InvitationDto): InvitationStatus {
  if (invitation.acceptedAt !== null) {
    return 'accepted';
  }
  if (invitation.revokedAt !== null) {
    return 'revoked';
  }
  const expiresAt = Date.parse(invitation.expiresAt);
  if (Number.isFinite(expiresAt) && expiresAt <= Date.now()) {
    return 'expired';
  }
  return 'pending';
}

const roleOptions = computed<SelectOption[]>(() =>
  INVITABLE_ROLES.map((role) => ({ value: role, label: roleLabel(role) })),
);

const pendingCount = computed(
  () =>
    props.pendingInvitations.filter((invitation) => invitationStatus(invitation) === 'pending')
      .length,
);

const revocableTargets = computed(() =>
  props.pendingInvitations.filter((invitation) => invitationStatus(invitation) === 'pending'),
);

function roleLabel(role: AccountRole): string {
  const key = `org.role.${role}`;
  const label = t(key);
  return label === key ? role : label;
}

function submitInvite(): void {
  inviteForm.post('/organizations/invitations', {
    preserveScroll: true,
    onSuccess: () => {
      inviteForm.reset('email');
    },
  });
}

function askRevoke(invitation: InvitationDto): void {
  revokeTarget.value = invitation;
  revokeOpen.value = true;
}

function confirmRevoke(): void {
  const target = revokeTarget.value;
  if (!target) {
    return;
  }
  revokeForm.delete(`/organizations/invitations/${encodeURIComponent(target.id)}`, {
    preserveScroll: true,
    onSuccess: () => {
      revokeOpen.value = false;
      revokeTarget.value = null;
    },
  });
}
</script>

<template>
  <AppLayout>
    <Head :title="t('org.invitations.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('org.invitations.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('org.invitations.description') }}</p>
      </header>

      <Card v-if="props.canInvite">
        <CardHeader>
          <CardTitle as="h2">Invite someone</CardTitle>
          <CardDescription>
            Send an invitation to join {{ props.account.name }}.
          </CardDescription>
        </CardHeader>

        <form class="grid gap-4" novalidate @submit.prevent="submitInvite">
          <CardContent class="grid gap-4 sm:grid-cols-[minmax(0,1fr)_12rem]">
            <div class="grid gap-2">
              <Label for="invitation-email">{{ t('auth.email') }}</Label>
              <Input
                id="invitation-email"
                v-model="inviteForm.email"
                type="email"
                name="email"
                inputmode="email"
                autocomplete="email"
                autocapitalize="none"
                spellcheck="false"
                required
                :aria-invalid="inviteForm.errors.email ? 'true' : undefined"
                :aria-describedby="inviteForm.errors.email ? 'invitation-email-error' : undefined"
              />
              <p
                v-if="inviteForm.errors.email"
                id="invitation-email-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ inviteForm.errors.email }}
              </p>
            </div>

            <div class="grid gap-2">
              <Label for="invitation-role">Role</Label>
              <Select
                id="invitation-role"
                v-model="inviteForm.role"
                name="role"
                :options="roleOptions"
                :aria-invalid="inviteForm.errors.role ? 'true' : undefined"
                :aria-describedby="inviteForm.errors.role ? 'invitation-role-error' : undefined"
                :disabled="inviteForm.processing"
              />
              <p
                v-if="inviteForm.errors.role"
                id="invitation-role-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ inviteForm.errors.role }}
              </p>
            </div>
          </CardContent>

          <CardFooter>
            <Button type="submit" :disabled="inviteForm.processing">
              <Mail class="size-4" aria-hidden="true" />
              Send invitation
            </Button>
          </CardFooter>
        </form>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2">Pending and past invitations</CardTitle>
          <CardDescription>
            <span class="tabular-nums">{{ pendingCount }}</span> pending of
            <span class="tabular-nums">{{ props.pendingInvitations.length }}</span> total.
          </CardDescription>
        </CardHeader>

        <CardContent class="grid gap-3">
          <div
            v-if="props.pendingInvitations.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
          >
            <ShieldQuestion class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium">No invitations yet</p>
            <p class="text-sm text-muted-foreground">
              <template v-if="props.canInvite">
                Invite a teammate with the form above.
              </template>
              <template v-else> Nobody has been invited to this organization. </template>
            </p>
          </div>

          <Table v-else caption="Organization invitations">
            <thead>
              <tr>
                <th scope="col">{{ t('auth.email') }}</th>
                <th scope="col">Role</th>
                <th scope="col">Status</th>
                <th scope="col">Expires</th>
                <th scope="col"><span class="sr-only">Actions</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="invitation in props.pendingInvitations" :key="invitation.id">
                <td class="font-medium break-all">{{ invitation.email }}</td>
                <td>{{ roleLabel(invitation.role) }}</td>
                <td>
                  <Badge :variant="STATUS_APPEARANCE[invitationStatus(invitation)].variant">
                    <component
                      :is="STATUS_APPEARANCE[invitationStatus(invitation)].icon"
                      class="size-3.5 shrink-0"
                      aria-hidden="true"
                    />
                    {{ STATUS_APPEARANCE[invitationStatus(invitation)].label }}
                  </Badge>
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  {{ formatDate(invitation.expiresAt) || '—' }}
                </td>
                <td class="text-end">
                  <Button
                    v-if="props.canRevokeInvitation && invitationStatus(invitation) === 'pending'"
                    variant="ghost"
                    size="sm"
                    @click="askRevoke(invitation)"
                  >
                    Revoke
                    <span class="sr-only">{{ invitation.email }}</span>
                  </Button>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="revokeOpen"
        title="Revoke invitation"
        description="The invitation link stops working immediately."
      >
        <p class="text-sm text-muted-foreground">
          <template v-if="revokeTarget">
            Revoke the pending invitation for {{ revokeTarget.email }}?
          </template>
          <template v-else>
            Revoke one of the
            <span class="tabular-nums">{{ revocableTargets.length }}</span>
            pending invitations?
          </template>
        </p>
        <p v-if="revokeForm.hasErrors" class="text-sm font-medium text-destructive" role="alert">
          The invitation could not be revoked. Try again.
        </p>
        <template #footer>
          <Button variant="outline" @click="revokeOpen = false">{{ t('common.cancel') }}</Button>
          <Button variant="destructive" :disabled="revokeForm.processing" @click="confirmRevoke">
            Revoke
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>

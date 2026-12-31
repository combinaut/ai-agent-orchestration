<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitList from "#app/kit/KitList.vue";
import KitTime from "#app/kit/KitTime.vue";
import {
  DEVICE_CAP,
  LOCK_OUT,
  NEW_LOG,
  SESSION_POLICY,
  SWITCH_OFF,
  type SafetyLoad,
  activityId,
  capitalize,
  deviceId,
} from "#app/safety/words.ts";
import type { Session } from "#app/session/Session.ts";
import SignOut from "#app/session/SignOut.vue";
import { kBlock, kBlockTitle, kList, kListItem } from "konsta/vue";

defineProps<{ state: SafetyLoad; session: Session; selected?: string; paused: boolean }>();
const emit = defineEmits<{ pick: [id: string]; reload: [] }>();
</script>

<template>
  <template v-if="state.kind === 'Loading'">
    <kit-empty
      title="Loading safety status…"
      text="Reading devices and activity log from the Mac."
    />
    <sign-out :session="session" />
  </template>
  <template v-else-if="state.kind === 'Failed'">
    <div class="kit-banner safety-err" role="alert">
      Could not load safety data.
      <button type="button" class="kit-link min-h-11 min-w-11" @click="emit('reload')">
        Try again
      </button>
    </div>
    <kit-empty title="Safety data unavailable" text="Check the Mac or try again in a moment." />
    <sign-out :session="session" />
  </template>
  <template v-else>
    <p class="kit-soft pt-2 px-safe-4 text-sm">
      Devices, session, and activity log · Captured
      <kit-time :utc="state.data.captured_utc" />
    </p>

    <kit-list v-if="state.data.devices.length > 0" title="Devices">
      <k-list-item
        v-for="device in state.data.devices"
        :key="deviceId(device)"
        link
        link-component="button"
        :link-props="{
          type: 'button',
          'aria-current': selected === deviceId(device) ? 'true' : undefined,
        }"
        class="kit-row"
        :title="device.name"
        :subtitle="`Paired ${device.paired}`"
        title-wrap-class="items-start!"
        title-font-size-ios="text-[1.0625rem]"
        title-font-size-material="text-base"
        @click="emit('pick', deviceId(device))"
      >
        <template #footer>
          <span class="inline-flex items-center gap-1.5 text-sm">
            <span
              v-if="device.current && !paused"
              class="safety-dot safety-dot-ok"
              aria-hidden="true"
            />
            <span>{{ device.current ? "This device" : "Paired" }}</span>
          </span>
        </template>
      </k-list-item>
    </kit-list>
    <template v-else>
      <k-block-title component="h2">Devices</k-block-title>
      <k-block strong inset>
        <p class="kit-soft">No paired devices.</p>
      </k-block>
    </template>
    <p v-if="state.data.devices.length >= DEVICE_CAP" class="kit-soft px-safe-4 pb-1 text-sm">
      Device limit reached ({{ state.data.devices.length }} of {{ DEVICE_CAP }} paired).
    </p>
    <p class="kit-soft px-safe-4 pb-2 text-sm">
      To lock a device out, run on the Mac:
      <code class="safety-code">{{ LOCK_OUT }}</code>
    </p>

    <k-block-title component="h2">Remote app</k-block-title>
    <k-list strong inset>
      <k-list-item
        title="Remote app is on"
        :subtitle="`Locks after ${SESSION_POLICY}`"
        title-font-size-ios="text-[1.0625rem]"
        title-font-size-material="text-base"
      >
        <template #footer>
          <span class="inline-flex items-center gap-1.5 text-sm">
            <span v-if="!paused" class="safety-dot safety-dot-ok" aria-hidden="true" />
            <span>Running</span>
          </span>
        </template>
      </k-list-item>
    </k-list>
    <p class="kit-soft px-safe-4 pb-2 text-sm">
      To switch off from the Mac:
      <code class="safety-code">{{ SWITCH_OFF }}</code>
    </p>
    <sign-out :session="session" />

    <k-block-title component="h2">Activity log</k-block-title>
    <p v-if="state.data.log === null" class="kit-banner safety-err" role="alert">
      The log cannot be read, so nobody can sign in. {{ NEW_LOG }}
    </p>
    <template v-else>
      <p v-if="state.data.log.full" class="kit-banner safety-err" role="alert">
        Sign-in and pairing are paused, because the log has no room. {{ NEW_LOG }}
      </p>
      <p class="kit-soft pt-2 px-safe-4 text-sm">
        The log is {{ state.data.log.percent }}% full. Newest first.
      </p>
      <k-block v-if="state.data.log.entries.length === 0" strong inset>
        <p class="kit-soft">No events recorded.</p>
      </k-block>
      <k-list v-else strong inset>
        <k-list-item
          v-for="(entry, index) in state.data.log.entries"
          :key="activityId(entry, index)"
          link
          link-component="button"
          :link-props="{
            type: 'button',
            'aria-current': selected === activityId(entry, index) ? 'true' : undefined,
          }"
          class="kit-row"
          :title="capitalize(entry.event)"
          :subtitle="entry.device ?? undefined"
          title-wrap-class="items-start!"
          title-font-size-ios="text-[1.0625rem]"
          title-font-size-material="text-base"
          @click="emit('pick', activityId(entry, index))"
        >
          <template #footer>
            <kit-time :utc="entry.time_utc" />
          </template>
        </k-list-item>
      </k-list>
    </template>
  </template>
</template>

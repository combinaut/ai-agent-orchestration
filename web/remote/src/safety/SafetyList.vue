<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitLine from "#app/kit/KitLine.vue";
import KitList from "#app/kit/KitList.vue";
import KitMark from "#app/kit/KitMark.vue";
import { capitalize } from "#app/kit/text.ts";
import KitTime from "#app/kit/KitTime.vue";
import {
  DEVICE_CAP,
  LOCK_OUT,
  NEW_LOG,
  SESSION_POLICY,
  SWITCH_OFF,
  type SafetyLoad,
  activityId,
  deviceId,
} from "#app/safety/words.ts";
import type { Session } from "#app/session/Session.ts";
import SignOut from "#app/session/SignOut.vue";
import { kBlock, kBlockTitle, kList } from "konsta/vue";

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
    <kit-list v-if="state.data.devices.length > 0" title="Devices">
      <kit-line
        v-for="device in state.data.devices"
        :key="deviceId(device)"
        :title="device.name"
        tappable
        :selected="selected === deviceId(device)"
        @pick="emit('pick', deviceId(device))"
      >
        <template v-if="device.current && !paused" #end><kit-mark sign="okay" /></template>
        {{ device.current ? "This device · " : "" }}Paired {{ device.paired }}
      </kit-line>
    </kit-list>
    <template v-else>
      <k-block-title component="h2">Devices</k-block-title>
      <k-block strong inset>
        <p class="kit-soft">No paired devices.</p>
      </k-block>
    </template>
    <p v-if="state.data.devices.length >= DEVICE_CAP" class="kit-footnote">
      Device limit reached ({{ state.data.devices.length }} of {{ DEVICE_CAP }} paired).
    </p>
    <p class="kit-footnote">
      To lock a device out, run on the Mac:
      <code class="safety-code">{{ LOCK_OUT }}</code>
    </p>

    <k-list strong inset>
      <kit-line title="Remote app is on">
        <template #end>
          <kit-mark v-if="!paused" sign="okay" />
        </template>
        Running · Locks after {{ SESSION_POLICY }}
      </kit-line>
    </k-list>
    <p class="kit-footnote">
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
      <p class="kit-footnote mt-2!">The log is {{ state.data.log.percent }}% full. Newest first.</p>
      <k-block v-if="state.data.log.entries.length === 0" strong inset>
        <p class="kit-soft">No events recorded.</p>
      </k-block>
      <k-list v-else strong inset>
        <kit-line
          v-for="(entry, index) in state.data.log.entries"
          :key="activityId(entry, index)"
          :title="capitalize(entry.event)"
          tappable
          :selected="selected === activityId(entry, index)"
          @pick="emit('pick', activityId(entry, index))"
        >
          <template #end><kit-time :utc="entry.time_utc" class="text-[0.89rem]" /></template>
          <template v-if="entry.device" #default>{{ entry.device }}</template>
        </kit-line>
      </k-list>
    </template>
    <p class="kit-footnote">
      Read from the Mac
      <kit-time :utc="state.data.captured_utc" />
    </p>
  </template>
</template>

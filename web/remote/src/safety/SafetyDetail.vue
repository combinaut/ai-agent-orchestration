<script setup lang="ts">
import KitFact from "#app/kit/KitFact.vue";
import { capitalize } from "#app/kit/text.ts";
import KitTime from "#app/kit/KitTime.vue";
import {
  DEVICE_CAP,
  LOCK_OUT,
  SWITCH_OFF,
  type SafetyItem,
  type SafetyLoad,
  logSpaceText,
  sessionPolicy,
} from "#app/safety/words.ts";

defineProps<{ state: SafetyLoad; item?: SafetyItem }>();
</script>

<template>
  <div class="px-safe-4 pb-2">
    <p v-if="state.kind === 'Loading'" class="kit-soft mt-2">Loading safety status…</p>
    <p v-else-if="state.kind === 'Failed'" class="kit-soft mt-2">
      Could not load safety data. Check the Mac or try again in a moment.
    </p>
    <template v-else>
      <dl v-if="item?.kind === 'device'" class="kit-facts @container">
        <kit-fact label="Device">{{ item.device.name }}</kit-fact>
        <kit-fact label="Paired">{{ item.device.paired }}</kit-fact>
        <kit-fact label="Status">{{ item.device.current ? "This device" : "Paired" }}</kit-fact>
        <kit-fact label="Lock out">
          <code class="safety-code">{{ LOCK_OUT }}</code>
        </kit-fact>
      </dl>
      <dl v-else-if="item?.kind === 'activity'" class="kit-facts @container">
        <kit-fact label="Event">{{ capitalize(item.entry.event) }}</kit-fact>
        <kit-fact v-if="item.entry.device" label="Device">{{ item.entry.device }}</kit-fact>
        <kit-fact label="Time"><kit-time :utc="item.entry.time_utc" /></kit-fact>
      </dl>
      <dl v-else class="kit-facts @container">
        <kit-fact label="Session">{{ sessionPolicy(state.data.stay) }}</kit-fact>
        <kit-fact label="Devices">
          {{ state.data.devices.length }} paired (cap: {{ DEVICE_CAP }})
        </kit-fact>
        <kit-fact label="Log space">{{ logSpaceText(state.data.log) }}</kit-fact>
        <kit-fact label="Lock out">
          <code class="safety-code">{{ LOCK_OUT }}</code>
        </kit-fact>
        <kit-fact label="Switch off">
          <code class="safety-code">{{ SWITCH_OFF }}</code>
        </kit-fact>
      </dl>
      <p class="kit-soft mt-3 px-2 text-sm">
        Use the Mac to lock out a device or switch off remote access.
      </p>
    </template>
  </div>
</template>

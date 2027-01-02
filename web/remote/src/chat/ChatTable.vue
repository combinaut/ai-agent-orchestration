<script setup lang="ts">
import ChatInline from "#app/chat/ChatInline.vue";
import type { Table } from "#app/chat/markdown.ts";

/** A table in a box that scrolls sideways when it is wider than the page. */
const { head, sides, rows } = defineProps<Table>();

const SIDES = { left: "text-left", center: "text-center", right: "text-right" };
const LONG = 14;
const looksOf = (text: string, column: number) => {
  const side = sides[column];

  return [side && SIDES[side], { "chat-long": text.length > LONG }];
};
</script>

<template>
  <div class="chat-table kit-sideways" role="group" aria-label="Table" tabindex="0">
    <table>
      <thead>
        <tr>
          <th v-for="(text, at) in head" :key="at" scope="col" :class="looksOf(text, at)">
            <div><chat-inline :text="text" /></div>
          </th>
        </tr>
      </thead>
      <tbody v-if="rows.length > 0">
        <tr v-for="(row, line) in rows" :key="line">
          <td v-for="(text, at) in row" :key="at" :class="looksOf(text, at)">
            <div><chat-inline :text="text" /></div>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

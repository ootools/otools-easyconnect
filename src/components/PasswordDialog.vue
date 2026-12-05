<script setup lang="ts">
import {ref} from 'vue';
defineProps<{profileName:string;savePassword?:boolean;error?:string}>();
const emit=defineEmits<{submit:[password:string];cancel:[]}>();
const password=ref('');
</script>
<template>
  <div class="modal-backdrop" @click.self="emit('cancel')">
    <section class="small-dialog" role="dialog" aria-modal="true" aria-labelledby="password-title">
      <button class="dialog-close" aria-label="关闭" @click="emit('cancel')">×</button>
      <p class="eyebrow">连接认证 · {{ profileName }}</p>
      <h2 id="password-title">输入 VPN 密码</h2>
      <p class="dialog-copy">{{savePassword?'本次输入会保存为宿主管理的私有数据，用于后续连接。':'密码仅用于本次连接，不会保存。'}}</p>
      <label class="dialog-field">密码<input v-model="password" type="password" autocomplete="current-password" autofocus @keyup.enter="password&&emit('submit',password)"></label>
      <div v-if="error" class="error-banner" role="alert">{{error}}</div>
      <div class="dialog-actions"><button class="button ghost" @click="emit('cancel')">取消</button><button class="button primary" :disabled="!password" @click="emit('submit',password)">继续连接</button></div>
    </section>
  </div>
</template>

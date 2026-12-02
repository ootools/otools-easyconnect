<script setup lang="ts">
import {ref,computed,onBeforeUnmount} from 'vue';
import type {Challenge} from '../types';
const props=defineProps<{challenge:Challenge;profileName:string}>();
const emit=defineEmits<{submit:[code:string];resend:[];cancel:[]}>();
const code=ref('');
const now=ref(Date.now()/1000);
const timer=setInterval(()=>now.value=Date.now()/1000,1000);
onBeforeUnmount(()=>clearInterval(timer));
const resendRemaining=computed(()=>props.challenge.resendAt===undefined?0:Math.max(0,Math.ceil(props.challenge.resendAt-now.value)));
</script>
<template>
 <div class="modal-backdrop" @click.self="emit('cancel')"><section class="sms-dialog" role="dialog" aria-modal="true" aria-labelledby="sms-title">
  <button class="dialog-close" aria-label="关闭" @click="emit('cancel')">×</button><div class="sms-icon">✦</div><p class="eyebrow">安全验证 · {{profileName}}</p><h2 id="sms-title">输入短信验证码</h2><p class="dialog-copy">验证码已发送至 <strong>{{props.challenge.maskedPhone||'绑定手机'}}</strong>，完成后会继续连接 VPN。</p>
  <input v-model="code" class="code-input" inputmode="numeric" autocomplete="one-time-code" maxlength="64" placeholder="请输入验证码" autofocus @keyup.enter="code.trim()&&emit('submit',code.trim())"><button class="button primary full" :disabled="!code.trim()" @click="emit('submit',code.trim())">验证并连接</button>
  <div class="resend-row"><span>没有收到验证码？</span><button class="text-button" :disabled="resendRemaining>0" @click="emit('resend')">{{resendRemaining>0?`${resendRemaining} 秒后重发`:'重新发送'}}</button></div><p class="privacy-note">验证码只在内存中使用，不会保存到配置文件。</p>
 </section></div>
</template>

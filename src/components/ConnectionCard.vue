<script setup lang="ts">
import type {Profile,Session} from '../types';import StatusPill from './StatusPill.vue';
defineProps<{profile:Profile;session?:Session;isSelected:boolean;isCurrent:boolean}>();
const emit=defineEmits<{connect:[];disconnect:[];select:[];edit:[];delete:[]}>();
const formatBytes=(n=0)=>n>1024**3?`${(n/1024**3).toFixed(1)} GB`:n>1024**2?`${(n/1024**2).toFixed(1)} MB`:`${Math.round(n/1024)} KB`;
</script>
<template>
 <article class="connection-card" :class="{focused:isSelected,current:isCurrent}">
  <div class="card-main">
   <div class="connection-avatar">{{(profile.name||'?').slice(0,1).toUpperCase()}}</div>
   <div class="connection-heading"><div class="card-title"><h3>{{profile.name||'未命名连接'}}</h3><span v-if="isCurrent" class="current-tag">当前出口</span></div><p>{{profile.gateway}}</p><StatusPill :status="session?.status||'disconnected'"/></div>
   <div class="card-actions">
    <button v-if="session?.status==='connected'" class="button ghost" @click="emit('select')">{{isCurrent?'当前连接':'设为当前'}}</button>
    <button v-if="session?.status==='connected'||session?.status==='connecting'||session?.status==='authenticating'||session?.status==='needs-input'" class="button danger-ghost" @click="emit('disconnect')">断开</button>
    <button v-else class="button primary" @click="emit('connect')">连接</button>
    <button class="more-button" aria-label="更多操作" @click="emit('edit')">•••</button>
   </div>
  </div>
  <div v-if="session?.status==='connected'" class="card-details"><span><b>SOCKS5</b> {{session.socksAddress}}</span><span><b>IP</b> {{session.assignedIp||'—'}}</span><span><b>流量</b> ↓{{formatBytes(session.downloaded)}} · ↑{{formatBytes(session.uploaded)}}</span><span v-if="session.dnsServers.length"><b>DNS</b> {{session.dnsServers.join(' · ')}}</span></div>
  <div v-if="session?.status==='needs-input'" class="challenge-banner"><span class="challenge-icon">✦</span><span>需要短信验证码才能完成登录</span><button class="text-button" @click="emit('connect')">继续验证 →</button></div>
  <div v-if="session?.error" class="error-line">{{session.error}}</div>
 </article>
</template>

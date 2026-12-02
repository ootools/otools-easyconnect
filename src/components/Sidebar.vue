<script setup lang="ts">
import type {Profile,Session} from '../types';
defineProps<{profiles:Profile[];sessions:Session[];selected:string|null;activeView:string}>();
const emit=defineEmits<{select:[id:string];view:[view:string];add:[]}>();
</script>
<template>
 <aside class="sidebar">
  <div class="brand"><div class="brand-mark">✓</div><div><strong>EasyConnect</strong><span>多 VPN 工作台</span></div></div>
  <nav class="main-nav" aria-label="主导航"><button :class="{active:activeView==='connections'}" @click="emit('view','connections')"><span class="nav-icon">⌘</span>连接</button><button :class="{active:activeView==='settings'}" @click="emit('view','settings')"><span class="nav-icon">⚙</span>设置</button></nav>
  <div class="sidebar-label"><span>我的连接</span><button class="icon-button" aria-label="添加连接" @click="emit('add')">＋</button></div>
  <div class="profile-nav"><button v-for="profile in profiles" :key="profile.id" class="profile-nav-item" :class="{selected:selected===profile.id}" @click="emit('select',profile.id)"><span class="profile-dot" :class="`dot-${sessions.find(s=>s.profileId===profile.id)?.status||'disconnected'}`"></span><span class="profile-nav-copy"><strong>{{profile.name||'未命名连接'}}</strong><small>{{sessions.find(s=>s.profileId===profile.id)?.status==='connected'?'在线':'离线'}}</small></span><span v-if="sessions.find(s=>s.profileId===profile.id)?.status==='needs-input'" class="alert-dot">!</span></button><div v-if="!profiles.length" class="empty-sidebar">还没有连接<br><button @click="emit('add')">添加第一个连接</button></div></div>
  <div class="sidebar-footer"><span class="secure-dot"></span><span>本机安全连接</span></div>
 </aside>
</template>

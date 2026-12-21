/* Farol — Cartografia Noturna (interatividade standalone, zero rede, zero inline JS) */
(function () {
  'use strict';

  const PORTS = {
    acesso: {
      id: 'acesso',
      index: '01',
      label: 'Acesso',
      island: 'Ilha do Cabo',
      coord: '23°53′18″S · 045°18′42″W',
      module: 'kit-auth',
      route: '/login',
      caption:
        'Entrada por e-mail e senha, link mágico, passkeys WebAuthn, TOTP/MFA e sessões revogáveis com mailer transacional desacoplado.',
      legs: ['entry-acesso'],
    },
    equipes: {
      id: 'equipes',
      index: '02',
      label: 'Equipes',
      island: 'Ilha da Caldeira',
      coord: '23°48′06″S · 045°14′15″W',
      module: 'kit-tenancy',
      route: '/equipe',
      caption:
        'Modelo unificado Account com UUIDv7: contas pessoais, organizações, convites e permissões checadas no servidor com isolamento RLS.',
      legs: ['entry-acesso', 'acesso-equipes'],
    },
    cobranca: {
      id: 'cobranca',
      index: '03',
      label: 'Cobrança',
      island: 'Ilha Oriental',
      coord: '23°55′44″S · 045°10′08″W',
      module: 'kit-billing',
      route: '/cobranca',
      caption:
        'Stripe, Polar.sh, AbacatePay e Woovi lado a lado com entitlements próprios, webhooks assinados, deduplicação e metadados fiscais Pix.',
      legs: ['entry-acesso', 'acesso-equipes', 'equipes-cobranca'],
    },
  };

  const PROVIDER_INFO = {
    stripe: {
      label: 'Stripe',
      mode: 'Cartão / recorrência internacional',
      note: 'Adaptador Stripe ativo (simulação): assinaturas recorrentes em BRL/USD, portal do cliente e webhooks verificados por assinatura HMAC.',
      pix: false,
      currency: 'R$',
    },
    polar: {
      label: 'Polar.sh',
      mode: 'Merchant of Record / USD',
      note: 'Adaptador Polar.sh ativo (simulação): checkout gerenciado e impostos globais tratados pelo provedor, com reconciliação por evento.',
      pix: false,
      currency: 'R$',
    },
    abacate_pay: {
      label: 'AbacatePay',
      mode: 'Pix nacional (v2)',
      note: 'Adaptador AbacatePay ativo (simulação): cobranças Pix com metadados fiscais (CPF/CNPJ e telefone) isolados na camada de cobrança.',
      pix: true,
      currency: 'R$',
    },
    woovi: {
      label: 'Woovi',
      mode: 'Pix instantâneo e recorrente',
      note: 'Adaptador Woovi ativo (simulação): emissão Pix com identificador de idempotência, webhook deduplicado e dados fiscais do pagador.',
      pix: true,
      currency: 'R$',
    },
  };

  const INITIAL_MEMBERS = {
    org: [
      {
        name: 'Marina Souza',
        initials: 'MS',
        email: 'marina@estudiovento.exemplo',
        role: 'owner',
        permissions: 'Faturamento, membros, módulos',
        status: 'active',
        statusLabel: 'Ativo',
      },
      {
        name: 'Rafael Lima',
        initials: 'RL',
        email: 'rafael@estudiovento.exemplo',
        role: 'admin',
        permissions: 'Membros, auditoria, bandeiras',
        status: 'active',
        statusLabel: 'Ativo',
      },
      {
        name: 'Clara Mendes',
        initials: 'CM',
        email: 'clara@estudiovento.exemplo',
        role: 'member',
        permissions: 'Operação diária, leitura',
        status: 'active',
        statusLabel: 'Ativo',
      },
      {
        name: 'Bruno Duarte',
        initials: 'BD',
        email: 'bruno@estudiovento.exemplo',
        role: 'member',
        permissions: 'Convite aguardando aceite',
        status: 'pending',
        statusLabel: 'Convite pendente',
      },
    ],
    personal: [
      {
        name: 'Marina Souza',
        initials: 'MS',
        email: 'marina@estudiovento.exemplo',
        role: 'owner',
        permissions: 'Conta pessoal (sem seletor de org)',
        status: 'active',
        statusLabel: 'Ativo',
      },
    ],
  };

  const ROLE_PERMISSIONS = {
    owner: 'Faturamento, membros, módulos',
    admin: 'Membros, auditoria, bandeiras',
    member: 'Convite aguardando aceite',
  };

  let activePort = 'acesso';
  let currentAuthMode = 'password';
  let currentAccountMode = 'org';
  let currentRoleFilter = 'all';
  let membersState = {
    org: INITIAL_MEMBERS.org.map((m) => ({ ...m })),
    personal: INITIAL_MEMBERS.personal.map((m) => ({ ...m })),
  };
  let currentAmount = 0;

  /* ---------- Utilitários seguros ---------- */
  function formatBRL(value) {
    const safe = Number.isFinite(value) && value >= 0 ? Math.round(value) : 0;
    return safe.toLocaleString('pt-BR', {
      style: 'currency',
      currency: 'BRL',
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    });
  }

  function formatBRLCompact(value) {
    const safe = Number.isFinite(value) && value >= 0 ? Math.round(value) : 0;
    return 'R$ ' + safe.toLocaleString('pt-BR');
  }

  function isValidEmail(value) {
    return /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(String(value).trim());
  }

  function initialsFromEmail(email) {
    const local = email.split('@')[0] || 'NV';
    const parts = local.split(/[._-]+/).filter(Boolean);
    if (parts.length >= 2) {
      return (parts[0][0] + parts[1][0]).toUpperCase();
    }
    return local.slice(0, 2).toUpperCase();
  }

  function nameFromEmail(email) {
    const local = email.split('@')[0] || 'Novo membro';
    return local
      .split(/[._-]+/)
      .filter(Boolean)
      .map((s) => s.charAt(0).toUpperCase() + s.slice(1))
      .join(' ');
  }

  /* ---------- Cabeçalho ao rolar ---------- */
  const header = document.querySelector('.site-header');
  if (header) {
    const updateHeader = () => {
      header.classList.toggle('is-scrolled', window.scrollY > 18);
    };
    updateHeader();
    window.addEventListener('scroll', updateHeader, { passive: true });
  }

  /* ---------- Sincronização do mapa, diário de bordo e interfaces ---------- */
  const hotspotBtns = Array.from(document.querySelectorAll('[data-port-hotspot]'));
  const logbookBtns = Array.from(document.querySelectorAll('[data-logbook-port]'));
  const showcaseTabs = Array.from(document.querySelectorAll('[data-showcase-tab]'));
  const routeLegs = Array.from(document.querySelectorAll('[data-route-leg]'));
  const showcasePanels = Array.from(document.querySelectorAll('[data-port-panel]'));

  const logCoord = document.getElementById('logbook-coord');
  const logModule = document.getElementById('logbook-module');
  const logIsland = document.getElementById('logbook-island');
  const logCaption = document.getElementById('logbook-caption');
  const chromeUrl = document.getElementById('showcase-url');
  const logJump = document.getElementById('logbook-jump');

  function selectPort(portId, options = {}) {
    const info = PORTS[portId];
    if (!info) return;
    activePort = portId;

    hotspotBtns.forEach((btn) => {
      const active = btn.dataset.portHotspot === portId;
      btn.classList.toggle('is-active', active);
      btn.setAttribute('aria-pressed', active ? 'true' : 'false');
    });

    logbookBtns.forEach((btn) => {
      const active = btn.dataset.logbookPort === portId;
      btn.setAttribute('aria-selected', active ? 'true' : 'false');
      btn.setAttribute('tabindex', active ? '0' : '-1');
    });

    showcaseTabs.forEach((tab) => {
      const active = tab.dataset.showcaseTab === portId;
      tab.setAttribute('aria-selected', active ? 'true' : 'false');
      tab.setAttribute('tabindex', active ? '0' : '-1');
    });

    routeLegs.forEach((leg) => {
      leg.classList.toggle('is-highlighted', info.legs.includes(leg.dataset.routeLeg));
    });

    showcasePanels.forEach((panel) => {
      panel.hidden = panel.dataset.portPanel !== portId;
    });

    if (logCoord) logCoord.textContent = info.coord;
    if (logModule) logModule.textContent = info.module;
    if (logIsland) logIsland.textContent = info.island;
    if (logCaption) logCaption.textContent = info.caption;
    if (chromeUrl) chromeUrl.textContent = 'app.exemplo.local' + info.route;
    if (logJump) logJump.textContent = 'Ver interface de ' + info.label;

    if (options.scrollToShowcase) {
      const target = document.getElementById('interfaces');
      if (target) {
        const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        target.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
      }
    }
  }

  function wireTabKeyboard(groupBtns, attrName) {
    const order = ['acesso', 'equipes', 'cobranca'];
    groupBtns.forEach((btn) => {
      btn.addEventListener('click', () => {
        selectPort(btn.dataset[attrName]);
      });
      btn.addEventListener('keydown', (event) => {
        const idx = order.indexOf(btn.dataset[attrName]);
        let nextIdx = -1;
        if (event.key === 'ArrowRight') nextIdx = (idx + 1) % order.length;
        else if (event.key === 'ArrowLeft') nextIdx = (idx - 1 + order.length) % order.length;
        else if (event.key === 'Home') nextIdx = 0;
        else if (event.key === 'End') nextIdx = order.length - 1;
        if (nextIdx >= 0) {
          event.preventDefault();
          const nextPort = order[nextIdx];
          selectPort(nextPort);
          const focusTarget = groupBtns.find((b) => b.dataset[attrName] === nextPort);
          if (focusTarget) focusTarget.focus();
        }
      });
    });
  }

  hotspotBtns.forEach((btn) => {
    btn.addEventListener('click', () => {
      selectPort(btn.dataset.portHotspot);
    });
  });

  wireTabKeyboard(logbookBtns, 'logbookPort');
  wireTabKeyboard(showcaseTabs, 'showcaseTab');

  // CTA "Traçar minha rota" — destaca a rota completa e leva para o diário/interface
  const heroCta = document.getElementById('hero-cta');
  if (heroCta) {
    heroCta.addEventListener('click', (event) => {
      event.preventDefault();
      selectPort(activePort);
      const diario = document.getElementById('diario');
      if (diario) {
        const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        diario.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
      }
      const firstLogTab = logbookBtns.find((b) => b.dataset.logbookPort === activePort);
      if (firstLogTab) {
        window.setTimeout(() => firstLogTab.focus({ preventScroll: true }), 260);
      }
    });
  }

  /* ---------- Painel 1: Acesso (demo login) ---------- */
  const authModeBtns = Array.from(document.querySelectorAll('[data-auth-mode]'));
  const passGroup = document.getElementById('auth-password-group');
  const emailGroup = document.getElementById('auth-email-group');
  const passkeyBox = document.getElementById('auth-passkey-box');
  const authSubmitBtn = document.getElementById('auth-submit-btn');
  const authForm = document.getElementById('demo-login-form');
  const authEmail = document.getElementById('auth-email');
  const authPassword = document.getElementById('auth-password');
  const authEmailErr = document.getElementById('auth-email-error');
  const authPassErr = document.getElementById('auth-password-error');
  const authStatus = document.getElementById('auth-status');

  function clearAuthErrors() {
    if (authEmail) authEmail.removeAttribute('aria-invalid');
    if (authPassword) authPassword.removeAttribute('aria-invalid');
    if (authEmailErr) authEmailErr.hidden = true;
    if (authPassErr) authPassErr.hidden = true;
    if (authStatus) authStatus.hidden = true;
  }

  authModeBtns.forEach((btn) => {
    btn.addEventListener('click', () => {
      currentAuthMode = btn.dataset.authMode;
      authModeBtns.forEach((b) =>
        b.setAttribute('aria-pressed', b === btn ? 'true' : 'false')
      );
      clearAuthErrors();
      if (emailGroup) emailGroup.hidden = currentAuthMode === 'passkey';
      if (passGroup) passGroup.hidden = currentAuthMode !== 'password';
      if (passkeyBox) passkeyBox.hidden = currentAuthMode !== 'passkey';
      if (authSubmitBtn) {
        if (currentAuthMode === 'password') authSubmitBtn.textContent = 'Simular entrada com senha';
        else if (currentAuthMode === 'magic') authSubmitBtn.textContent = 'Simular envio de link mágico';
        else authSubmitBtn.textContent = 'Simular desafio Passkey';
      }
    });
  });

  if (authForm) {
    const authSubmit = authForm.querySelector('[data-demo-js-submit]');
    if (authSubmit) authSubmit.disabled = false;
    authForm.addEventListener('submit', (event) => {
      event.preventDefault();
      clearAuthErrors();
      let firstInvalid = null;

      if (currentAuthMode !== 'passkey') {
        if (!authEmail || !isValidEmail(authEmail.value)) {
          if (authEmail) authEmail.setAttribute('aria-invalid', 'true');
          if (authEmailErr) {
            authEmailErr.textContent = 'Informe um e-mail válido no formato nome@dominio.com.';
            authEmailErr.hidden = false;
          }
          firstInvalid = firstInvalid || authEmail;
        }
      }

      if (currentAuthMode === 'password') {
        if (!authPassword || authPassword.value.trim().length < 8) {
          if (authPassword) authPassword.setAttribute('aria-invalid', 'true');
          if (authPassErr) {
            authPassErr.textContent = 'A senha de exemplo precisa ter pelo menos 8 caracteres.';
            authPassErr.hidden = false;
          }
          firstInvalid = firstInvalid || authPassword;
        }
      }

      if (firstInvalid) {
        firstInvalid.focus();
        return;
      }

      if (authStatus) {
        if (currentAuthMode === 'password') {
          authStatus.textContent =
            'Simulação concluída: sessão local criada para ' +
            authEmail.value.trim() +
            '. Nenhum dado foi enviado pela rede.';
        } else if (currentAuthMode === 'magic') {
          authStatus.textContent =
            'Simulação concluída: link mágico de uso único preparado para ' +
            authEmail.value.trim() +
            '. Nenhum e-mail real foi disparado.';
        } else {
          authStatus.textContent =
            'Simulação concluída: desafio WebAuthn verificado localmente sem credencial real.';
        }
        authStatus.hidden = false;
      }
    });
  }

  /* ---------- Painel 2: Equipes (membros e convite em memória) ---------- */
  const accountSelect = document.getElementById('account-switcher');
  const roleFilterBtns = Array.from(document.querySelectorAll('[data-role-filter]'));
  const inviteToggle = document.getElementById('invite-toggle-btn');
  const inviteDrawer = document.getElementById('invite-drawer');
  const inviteForm = document.getElementById('demo-invite-form');
  const inviteEmail = document.getElementById('invite-email');
  const inviteRole = document.getElementById('invite-role');
  const inviteErr = document.getElementById('invite-email-error');
  const teamStatus = document.getElementById('team-status');
  const membersTbody = document.getElementById('members-tbody');
  const membersEmpty = document.getElementById('members-empty');
  const membersCount = document.getElementById('members-count');

  function renderMembers() {
    if (!membersTbody) return;
    const list = membersState[currentAccountMode] || [];
    const filtered =
      currentRoleFilter === 'all'
        ? list
        : list.filter((m) => m.role === currentRoleFilter);

    while (membersTbody.firstChild) {
      membersTbody.removeChild(membersTbody.firstChild);
    }

    if (membersCount) {
      membersCount.textContent =
        filtered.length + (filtered.length === 1 ? ' registro' : ' registros');
    }

    if (filtered.length === 0) {
      if (membersEmpty) membersEmpty.hidden = false;
      return;
    }
    if (membersEmpty) membersEmpty.hidden = true;

    filtered.forEach((member) => {
      const tr = document.createElement('tr');

      const tdMember = document.createElement('td');
      const wrap = document.createElement('div');
      wrap.className = 'member-cell';
      const avatar = document.createElement('span');
      avatar.className = 'avatar-initials';
      avatar.setAttribute('aria-hidden', 'true');
      avatar.textContent = member.initials;
      const meta = document.createElement('div');
      const nameEl = document.createElement('span');
      nameEl.className = 'member-name';
      nameEl.textContent = member.name;
      const emailEl = document.createElement('span');
      emailEl.className = 'member-email';
      emailEl.textContent = member.email;
      meta.appendChild(nameEl);
      meta.appendChild(emailEl);
      wrap.appendChild(avatar);
      wrap.appendChild(meta);
      tdMember.appendChild(wrap);

      const tdRole = document.createElement('td');
      const roleSpan = document.createElement('span');
      roleSpan.className = 'role-pill';
      roleSpan.textContent = member.role;
      tdRole.appendChild(roleSpan);

      const tdPerm = document.createElement('td');
      tdPerm.className = 'perm-text';
      tdPerm.textContent = member.permissions;

      const tdStatus = document.createElement('td');
      const badge = document.createElement('span');
      badge.className =
        member.status === 'active'
          ? 'status-pill status-pill-ok'
          : 'status-pill status-pill-pending';
      badge.textContent = (member.status === 'active' ? '● ' : '◷ ') + member.statusLabel;
      tdStatus.appendChild(badge);

      tr.appendChild(tdMember);
      tr.appendChild(tdRole);
      tr.appendChild(tdPerm);
      tr.appendChild(tdStatus);
      membersTbody.appendChild(tr);
    });
  }

  if (accountSelect) {
    accountSelect.addEventListener('change', () => {
      currentAccountMode = accountSelect.value === 'personal' ? 'personal' : 'org';
      if (inviteToggle) {
        inviteToggle.hidden = currentAccountMode === 'personal';
        inviteToggle.setAttribute('aria-expanded', 'false');
      }
      if (inviteDrawer && currentAccountMode === 'personal') {
        inviteDrawer.hidden = true;
      }
      renderMembers();
      if (teamStatus) {
        teamStatus.textContent =
          currentAccountMode === 'personal'
            ? 'Modo conta pessoal: convites e seletor de organização ficam ocultos.'
            : 'Modo organização: Estúdio Vento selecionado com isolamento RLS por conta.';
        teamStatus.hidden = false;
      }
    });
  }

  roleFilterBtns.forEach((btn) => {
    btn.addEventListener('click', () => {
      currentRoleFilter = btn.dataset.roleFilter;
      roleFilterBtns.forEach((b) =>
        b.setAttribute('aria-pressed', b === btn ? 'true' : 'false')
      );
      renderMembers();
    });
  });

  if (inviteToggle && inviteDrawer) {
    inviteToggle.addEventListener('click', () => {
      const opening = inviteDrawer.hidden;
      inviteDrawer.hidden = !opening;
      inviteToggle.setAttribute('aria-expanded', opening ? 'true' : 'false');
      if (opening && inviteEmail) inviteEmail.focus();
    });
  }

  if (inviteForm && inviteEmail && inviteRole) {
    const inviteSubmit = inviteForm.querySelector('[data-demo-js-submit]');
    if (inviteSubmit) inviteSubmit.disabled = false;
    inviteForm.addEventListener('submit', (event) => {
      event.preventDefault();
      inviteEmail.removeAttribute('aria-invalid');
      if (inviteErr) inviteErr.hidden = true;

      const email = inviteEmail.value.trim();
      if (!isValidEmail(email)) {
        inviteEmail.setAttribute('aria-invalid', 'true');
        if (inviteErr) {
          inviteErr.textContent = 'Digite um e-mail válido para simular o convite.';
          inviteErr.hidden = false;
        }
        inviteEmail.focus();
        return;
      }

      const role = inviteRole.value;
      membersState.org.unshift({
        name: nameFromEmail(email),
        initials: initialsFromEmail(email),
        email,
        role,
        permissions: ROLE_PERMISSIONS[role] || 'Convite aguardando aceite',
        status: 'pending',
        statusLabel: 'Convite pendente',
      });

      currentAccountMode = 'org';
      if (accountSelect) accountSelect.value = 'org';
      currentRoleFilter = 'all';
      roleFilterBtns.forEach((b) =>
        b.setAttribute('aria-pressed', b.dataset.roleFilter === 'all' ? 'true' : 'false')
      );
      renderMembers();
      inviteEmail.value = '';
      if (inviteDrawer) inviteDrawer.hidden = true;
      if (inviteToggle) inviteToggle.setAttribute('aria-expanded', 'false');
      if (teamStatus) {
        teamStatus.textContent =
          'Convite simulado adicionado localmente para ' + email + ' (' + role + ').';
        teamStatus.hidden = false;
      }
    });
  }

  renderMembers();

  /* ---------- Painel 3: Cobrança (provedores e planos ilustrativos) ---------- */
  const providerBtns = Array.from(document.querySelectorAll('[data-provider]'));
  const adapterNote = document.getElementById('billing-adapter-note');
  const pixMetaPreview = document.getElementById('pix-meta-preview');
  const planSelectBtns = Array.from(document.querySelectorAll('[data-plan-select]'));
  const billingStatus = document.getElementById('billing-status');
  let activeProvider = 'stripe';

  function updateProvider(providerId) {
    const info = PROVIDER_INFO[providerId];
    if (!info) return;
    activeProvider = providerId;
    providerBtns.forEach((b) =>
      b.setAttribute('aria-pressed', b.dataset.provider === providerId ? 'true' : 'false')
    );
    if (adapterNote) adapterNote.textContent = info.note;
    if (pixMetaPreview) pixMetaPreview.hidden = !info.pix;
    if (billingStatus) billingStatus.hidden = true;
  }

  providerBtns.forEach((btn) => {
    btn.addEventListener('click', () => updateProvider(btn.dataset.provider));
  });

  planSelectBtns.forEach((btn) => {
    btn.addEventListener('click', () => {
      const planName = btn.dataset.planSelect;
      const prov = PROVIDER_INFO[activeProvider];
      if (billingStatus) {
        billingStatus.textContent =
          'Simulação: plano de exemplo “' +
          planName +
          '” selecionado via ' +
          prov.label +
          ' (' +
          prov.mode +
          '). Nenhum checkout real foi aberto.';
        billingStatus.hidden = false;
      }
    });
  });

  /* ---------- Oferta Pague Quanto Quiser (R$ 0 explícito, sem checkout real) ---------- */
  const presetBtns = Array.from(document.querySelectorAll('[data-pwyw-preset]'));
  const customInput = document.getElementById('pwyw-custom');
  const customError = document.getElementById('pwyw-error');
  const pwywSummary = document.getElementById('pwyw-summary');
  const pwywForm = document.getElementById('pwyw-form');
  const pwywSubmit = document.getElementById('pwyw-submit');
  const pwywConfirmation = document.getElementById('pwyw-confirmation');
  const pwywConfirmText = document.getElementById('pwyw-confirm-text');

  function updateAmount(value, fromPreset) {
    currentAmount = value;
    presetBtns.forEach((btn) => {
      btn.setAttribute('aria-pressed', Number(btn.dataset.pwywPreset) === value ? 'true' : 'false');
    });
    if (fromPreset && customInput) {
      customInput.value = String(value);
      customInput.removeAttribute('aria-invalid');
      if (customError) customError.hidden = true;
    }
    if (pwywSummary) {
      if (value === 0) {
        pwywSummary.textContent =
          'Valor escolhido: R$ 0,00. Você teria acesso integral ao código-fonte demonstrado nesta página, sem cartão e sem assinatura.';
      } else {
        pwywSummary.textContent =
          'Apoio escolhido: ' +
          formatBRL(value) +
          ' (simulação). O mesmo código-fonte completo — nenhuma funcionalidade fica travada no R$ 0.';
      }
    }
    if (pwywSubmit) {
      pwywSubmit.textContent = 'Continuar com ' + formatBRLCompact(value);
    }
    if (pwywConfirmation) pwywConfirmation.hidden = true;
  }

  presetBtns.forEach((btn) => {
    btn.addEventListener('click', () => {
      updateAmount(Number(btn.dataset.pwywPreset), true);
    });
  });

  if (customInput) {
    customInput.addEventListener('input', () => {
      const raw = customInput.value.trim();
      if (raw === '') {
        customInput.removeAttribute('aria-invalid');
        if (customError) customError.hidden = true;
        updateAmount(0, false);
        return;
      }
      const num = Number(raw.replace(',', '.'));
      if (!Number.isFinite(num) || num < 0) {
        customInput.setAttribute('aria-invalid', 'true');
        if (customError) {
          customError.textContent = 'Informe R$ 0 ou um valor inteiro positivo.';
          customError.hidden = false;
        }
        return;
      }
      customInput.removeAttribute('aria-invalid');
      if (customError) customError.hidden = true;
      updateAmount(Math.floor(num), false);
    });
  }

  if (pwywForm) {
    const pwywBtn = pwywForm.querySelector('[data-demo-js-submit]');
    if (pwywBtn) pwywBtn.disabled = false;
    pwywForm.addEventListener('submit', (event) => {
      event.preventDefault();
      if (customInput && customInput.value.trim() !== '') {
        const parsed = Number(customInput.value.trim().replace(',', '.'));
        if (!Number.isFinite(parsed) || parsed < 0) {
          customInput.setAttribute('aria-invalid', 'true');
          if (customError) {
            customError.textContent = 'Informe R$ 0 ou um valor inteiro positivo.';
            customError.hidden = false;
          }
          customInput.focus();
          return;
        }
      }
      if (pwywConfirmText) {
        pwywConfirmText.textContent =
          'Valor registrado apenas localmente: ' +
          formatBRL(currentAmount) +
          '. Nenhum pagamento foi processado, nenhum cartão foi pedido e nenhum dado saiu do seu navegador. Este é um protótipo demonstrativo.';
      }
      if (pwywConfirmation) pwywConfirmation.hidden = false;
    });
  }

  // Estado inicial coerente
  selectPort('acesso');
  updateAmount(0, true);
})();

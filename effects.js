(() => {
  'use strict';

  const canvas = document.querySelector('#hero-canvas');
  const hero = document.querySelector('.hero');
  const cardElements = Array.from(document.querySelectorAll('[data-effect-card]'));
  const motionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
  const pointerQuery = window.matchMedia('(hover: hover) and (pointer: fine)');
  const step = 1000 / 120;
  const visibleCards = new Set();
  const clamp = (value, min, max) => Math.min(max, Math.max(min, value));

  let heroRenderer = null;
  let heroVisible = false;
  let pageVisible = !document.hidden;
  let frameId = 0;
  let lastFrame = 0;
  let lastHeroDraw = 0;
  let accumulator = 0;

  function createHeroRenderer() {
    if (!canvas) return null;

    let gl;
    try {
      gl = canvas.getContext('webgl', {
        alpha: false,
        antialias: false,
        depth: false,
        stencil: false,
        powerPreference: 'low-power'
      });
    } catch {
      return null;
    }
    if (!gl) return null;

    const vertexSource = `
      attribute vec2 a_position;
      void main() {
        gl_Position = vec4(a_position, 0.0, 1.0);
      }
    `;
    const fragmentSource = `
      precision mediump float;
      uniform vec2 u_resolution;
      uniform float u_time;
      uniform vec2 u_pointer;

      float hash(vec2 p) {
        return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453123);
      }

      void main() {
        vec2 uv = gl_FragCoord.xy / u_resolution.xy;
        vec2 aspect = vec2(u_resolution.x / u_resolution.y, 1.0);
        vec2 point = (uv - 0.5) * aspect;
        vec2 pointer = (u_pointer - 0.5) * aspect;
        float distanceToPointer = length(point - pointer);
        float glow = exp(-distanceToPointer * 4.0);
        float wave = sin(point.x * 5.0 + u_time * 0.08) * 0.5 + 0.5;
        vec3 base = mix(vec3(0.035, 0.055, 0.075), vec3(0.065, 0.105, 0.125), uv.y);
        vec3 tint = mix(vec3(0.12, 0.32, 0.25), vec3(0.18, 0.24, 0.38), uv.x);
        vec3 color = base + tint * glow * (0.18 + wave * 0.04);
        float grain = hash(gl_FragCoord.xy) - 0.5;
        color += grain / 255.0;
        gl_FragColor = vec4(color, 1.0);
      }
    `;

    function compileShader(type, source) {
      const shader = gl.createShader(type);
      if (!shader) return null;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        gl.deleteShader(shader);
        return null;
      }
      return shader;
    }

    const vertexShader = compileShader(gl.VERTEX_SHADER, vertexSource);
    const fragmentShader = compileShader(gl.FRAGMENT_SHADER, fragmentSource);
    if (!vertexShader || !fragmentShader) return null;

    const program = gl.createProgram();
    if (!program) return null;
    gl.attachShader(program, vertexShader);
    gl.attachShader(program, fragmentShader);
    gl.linkProgram(program);
    gl.deleteShader(vertexShader);
    gl.deleteShader(fragmentShader);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;

    const buffer = gl.createBuffer();
    const position = gl.getAttribLocation(program, 'a_position');
    if (!buffer || position < 0) return null;

    gl.useProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([
      -1, -1, 1, -1, -1, 1,
      -1, 1, 1, -1, 1, 1
    ]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(position);
    gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);

    const resolutionLocation = gl.getUniformLocation(program, 'u_resolution');
    const timeLocation = gl.getUniformLocation(program, 'u_time');
    const pointerLocation = gl.getUniformLocation(program, 'u_pointer');
    const pointer = { x: 0.5, y: 0.5, targetX: 0.5, targetY: 0.5 };

    function resize() {
      const rect = canvas.getBoundingClientRect();
      const ratio = Math.min(window.devicePixelRatio || 1, 1.5);
      const width = Math.max(1, Math.round(rect.width * ratio));
      const height = Math.max(1, Math.round(rect.height * ratio));
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }
      gl.viewport(0, 0, width, height);
      gl.uniform2f(resolutionLocation, width, height);
    }

    function draw(time) {
      pointer.x += (pointer.targetX - pointer.x) * 0.08;
      pointer.y += (pointer.targetY - pointer.y) * 0.08;
      gl.uniform1f(timeLocation, time * 0.001);
      gl.uniform2f(pointerLocation, pointer.x, pointer.y);
      gl.drawArrays(gl.TRIANGLES, 0, 6);
    }

    function setPointer(event) {
      const rect = canvas.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      pointer.targetX = clamp((event.clientX - rect.left) / rect.width, 0, 1);
      pointer.targetY = clamp(1 - (event.clientY - rect.top) / rect.height, 0, 1);
    }

    function resetPointer() {
      pointer.targetX = 0.5;
      pointer.targetY = 0.5;
    }

    return { draw, resize, setPointer, resetPointer };
  }

  const cards = cardElements.map((element, index) => ({
    element,
    index,
    x: 0,
    y: 0,
    vx: 0,
    vy: 0,
    targetX: 0,
    targetY: 0,
    dragging: false,
    pointerId: null,
    lastPointerX: 0,
    lastPointerY: 0,
    lastPointerTime: 0,
    dragStartX: 0,
    dragStartY: 0,
    dragOriginX: 0,
    dragOriginY: 0,
    bounds: null
  }));

  function canInteract() {
    return pointerQuery.matches && !motionQuery.matches;
  }

  function measureCard(card) {
    const rect = card.element.getBoundingClientRect();
    card.bounds = {
      left: rect.left - card.x,
      top: rect.top - card.y,
      width: rect.width,
      height: rect.height
    };
  }

  function updateGlow(card, event) {
    if (!card.bounds) measureCard(card);
    const bounds = card.bounds;
    if (!bounds || !bounds.width || !bounds.height) return;
    const x = clamp((event.clientX - bounds.left) / bounds.width, 0, 1) * 100;
    const y = clamp((event.clientY - bounds.top) / bounds.height, 0, 1) * 100;
    card.element.style.setProperty('--glow-x', `${x}%`);
    card.element.style.setProperty('--glow-y', `${y}%`);
  }

  function updateTarget(card, event) {
    if (!canInteract()) return;
    if (!card.bounds) measureCard(card);
    const bounds = card.bounds;
    if (!bounds || !bounds.width || !bounds.height) return;

    const centerX = bounds.left + bounds.width / 2;
    const centerY = bounds.top + bounds.height / 2;
    let offsetX = (event.clientX - centerX) / (bounds.width / 2);
    let offsetY = (event.clientY - centerY) / (bounds.height / 2);
    let distance = Math.hypot(offsetX, offsetY);
    if (distance < 0.01) {
      offsetX = card.index % 2 === 0 ? -0.25 : 0.25;
      offsetY = -0.25;
      distance = Math.hypot(offsetX, offsetY);
    }
    const force = Math.max(0, 1 - distance) * 20;
    card.targetX = clamp(-offsetX / distance * force, -24, 24);
    card.targetY = clamp(-offsetY / distance * force, -24, 24);
    updateGlow(card, event);
    requestFrame();
  }

  function releaseTarget(card) {
    card.targetX = 0;
    card.targetY = 0;
    requestFrame();
  }

  function startDrag(card, event) {
    if (!canInteract() || event.button !== 0) return;
    measureCard(card);
    card.dragging = true;
    card.pointerId = event.pointerId;
    card.dragStartX = event.clientX;
    card.dragStartY = event.clientY;
    card.dragOriginX = card.x;
    card.dragOriginY = card.y;
    card.lastPointerX = event.clientX;
    card.lastPointerY = event.clientY;
    card.lastPointerTime = event.timeStamp || performance.now();
    card.element.classList.add('is-dragging');
    if (card.element.setPointerCapture) {
      try {
        card.element.setPointerCapture(event.pointerId);
      } catch {
        card.dragging = false;
        card.pointerId = null;
        card.element.classList.remove('is-dragging');
        return;
      }
    }
    event.preventDefault();
    requestFrame();
  }

  function moveDrag(card, event) {
    const now = event.timeStamp || performance.now();
    const elapsed = Math.max(8, now - card.lastPointerTime);
    card.vx = clamp((event.clientX - card.lastPointerX) / elapsed * 16, -14, 14);
    card.vy = clamp((event.clientY - card.lastPointerY) / elapsed * 16, -14, 14);
    card.targetX = clamp(card.dragOriginX + event.clientX - card.dragStartX, -40, 40);
    card.targetY = clamp(card.dragOriginY + event.clientY - card.dragStartY, -40, 40);
    card.lastPointerX = event.clientX;
    card.lastPointerY = event.clientY;
    card.lastPointerTime = now;
    updateGlow(card, event);
    requestFrame();
  }

  function endDrag(card, event) {
    if (!card.dragging || event.pointerId !== card.pointerId) return;
    if (card.element.hasPointerCapture && card.element.hasPointerCapture(card.pointerId)) {
      card.element.releasePointerCapture(card.pointerId);
    }
    card.dragging = false;
    card.pointerId = null;
    card.targetX = 0;
    card.targetY = 0;
    card.element.classList.remove('is-dragging');
    requestFrame();
  }

  function updateCards() {
    let moving = false;
    for (const card of cards) {
      if (!visibleCards.has(card.element)) continue;
      card.vx = (card.vx + (card.targetX - card.x) * 0.14) * 0.82;
      card.vy = (card.vy + (card.targetY - card.y) * 0.14) * 0.82;
      card.x += card.vx;
      card.y += card.vy;
      const settled = Math.abs(card.targetX - card.x) < 0.05
        && Math.abs(card.targetY - card.y) < 0.05
        && Math.abs(card.vx) < 0.05
        && Math.abs(card.vy) < 0.05;
      if (settled) {
        card.x = card.targetX;
        card.y = card.targetY;
        card.vx = 0;
        card.vy = 0;
      } else {
        moving = true;
      }
    }
    return moving;
  }

  function cardsNeedFrame() {
    for (const card of cards) {
      if (!visibleCards.has(card.element)) continue;
      if (card.dragging
        || Math.abs(card.targetX - card.x) >= 0.05
        || Math.abs(card.targetY - card.y) >= 0.05
        || Math.abs(card.vx) >= 0.05
        || Math.abs(card.vy) >= 0.05) return true;
    }
    return false;
  }

  function renderCards() {
    for (const card of cards) {
      if (!motionQuery.matches && !visibleCards.has(card.element)) continue;
      const rotateY = clamp(card.x * 0.12, -4, 4);
      const rotateX = clamp(-card.y * 0.12, -4, 4);
      card.element.style.setProperty('--card-x', `${card.x.toFixed(2)}px`);
      card.element.style.setProperty('--card-y', `${card.y.toFixed(2)}px`);
      card.element.style.setProperty('--rotate-x', `${rotateX.toFixed(2)}deg`);
      card.element.style.setProperty('--rotate-y', `${rotateY.toFixed(2)}deg`);
    }
  }

  function resetCards() {
    for (const card of cards) {
      card.x = 0;
      card.y = 0;
      card.vx = 0;
      card.vy = 0;
      card.targetX = 0;
      card.targetY = 0;
      card.dragging = false;
      card.pointerId = null;
      card.bounds = null;
      card.element.classList.remove('is-dragging');
    }
    renderCards();
  }

  function frame(now) {
    frameId = 0;
    if (!pageVisible || motionQuery.matches) {
      lastFrame = 0;
      return;
    }
    const delta = lastFrame ? Math.min(now - lastFrame, 50) : step;
    lastFrame = now;

    if (heroVisible && heroRenderer && now - lastHeroDraw >= 1000 / 30) {
      heroRenderer.draw(now);
      lastHeroDraw = now;
    }

    let cardsMoving = false;
    if (visibleCards.size) {
      accumulator = Math.min(accumulator + delta, 100);
      while (accumulator >= step) {
        cardsMoving = updateCards() || cardsMoving;
        accumulator -= step;
      }
      renderCards();
    }

    const heroAnimating = heroVisible && heroRenderer;
    const cardsAnimating = cardsMoving || cardsNeedFrame();
    if (pageVisible && (heroAnimating || cardsAnimating)) {
      frameId = requestAnimationFrame(frame);
    } else {
      lastFrame = 0;
      accumulator = 0;
    }
  }

  function requestFrame() {
    if (frameId || motionQuery.matches || !pageVisible) return;
    if (!heroVisible && visibleCards.size === 0) return;
    frameId = requestAnimationFrame(frame);
  }

  function refreshHero() {
    if (!heroRenderer) return;
    heroRenderer.resize();
    if (motionQuery.matches) {
      if (heroVisible) heroRenderer.draw(0);
    } else {
      requestFrame();
    }
  }

  function onMotionChange() {
    if (frameId) cancelAnimationFrame(frameId);
    frameId = 0;
    lastFrame = 0;
    accumulator = 0;
    if (motionQuery.matches) {
      resetCards();
      refreshHero();
    } else {
      cards.forEach((card) => { card.bounds = null; });
      requestFrame();
    }
  }

  function onVisibilityChange() {
    pageVisible = !document.hidden;
    if (!pageVisible && frameId) cancelAnimationFrame(frameId);
    frameId = 0;
    lastFrame = 0;
    if (pageVisible) requestFrame();
  }

  heroRenderer = createHeroRenderer();
  if (canvas && !heroRenderer) canvas.style.display = 'none';
  if (heroRenderer) {
    heroRenderer.resize();
    if (motionQuery.matches) heroRenderer.draw(0);
  }

  for (const card of cards) {
    const element = card.element;
    element.addEventListener('pointerenter', (event) => {
      if (!canInteract()) return;
      measureCard(card);
      updateTarget(card, event);
    });
    element.addEventListener('pointermove', (event) => {
      if (!canInteract()) return;
      if (card.dragging && event.pointerId === card.pointerId) {
        moveDrag(card, event);
      } else {
        updateTarget(card, event);
      }
    });
    element.addEventListener('pointerleave', () => {
      if (!card.dragging) releaseTarget(card);
    });
    element.addEventListener('pointerdown', (event) => startDrag(card, event));
    element.addEventListener('pointerup', (event) => endDrag(card, event));
    element.addEventListener('pointercancel', (event) => endDrag(card, event));
  }

  if (hero && heroRenderer && pointerQuery.matches) {
    hero.addEventListener('pointermove', (event) => {
      if (motionQuery.matches) return;
      heroRenderer.setPointer(event);
      requestFrame();
    }, { passive: true });
    hero.addEventListener('pointerleave', () => {
      heroRenderer.resetPointer();
      requestFrame();
    }, { passive: true });
  }

  if ('IntersectionObserver' in window) {
    const heroObserver = new IntersectionObserver((entries) => {
      heroVisible = entries.some((entry) => entry.isIntersecting);
      if (heroVisible) refreshHero();
      requestFrame();
    }, { threshold: 0.01 });
    if (hero) heroObserver.observe(hero);

    const cardObserver = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) visibleCards.add(entry.target);
        else visibleCards.delete(entry.target);
      }
      requestFrame();
    }, { threshold: 0.01 });
    cards.forEach((card) => cardObserver.observe(card.element));
  } else {
    heroVisible = Boolean(hero);
    cards.forEach((card) => visibleCards.add(card.element));
  }

  if ('ResizeObserver' in window && canvas) {
    const resizeObserver = new ResizeObserver(refreshHero);
    resizeObserver.observe(canvas);
  }
  window.addEventListener('resize', () => {
    cards.forEach((card) => { card.bounds = null; });
    refreshHero();
  }, { passive: true });
  window.addEventListener('scroll', () => {
    cards.forEach((card) => { card.bounds = null; });
  }, { passive: true });
  document.addEventListener('visibilitychange', onVisibilityChange);
  if (motionQuery.addEventListener) motionQuery.addEventListener('change', onMotionChange);
  else motionQuery.addListener(onMotionChange);

  if (motionQuery.matches) resetCards();
  else requestFrame();
})();

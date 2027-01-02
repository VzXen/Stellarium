// Draw once at the banner's actual aspect ratio. A fixed seed keeps the
// ridgelines, stars and print texture stable across profile changes.
(() => {
  const canvas = document.querySelector(".horizon");
  const context = canvas.getContext("2d");
  if (!context) return;
  const profile = document.querySelector("#homeProfileValue");
  const panel = profile.closest(".profile-panel");
  const palettes = {
    balanced: ["#181920", "#523533", "#d6774a", "#ffbf7b", "#fff0c5", "#983f24"],
    performance: ["#1a151b", "#60262b", "#ec502a", "#ff9152", "#ffebad", "#b32618"],
    eco: ["#111d23", "#214043", "#478986", "#8bdabe", "#fff4ce", "#226261"]
  };
  function draw() {
    const {clientWidth: width, clientHeight: height} = canvas;
    if (!width || !height) return;
    const scale = Math.min(devicePixelRatio, 2, 1800 / width, 900 / height);
    const key = `${width}:${height}:${scale}:${panel.dataset.profile}`;
    if (canvas.dataset.rendered === key) return;
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const ctx = context;
    ctx.scale(scale, scale);
    let seed = 7103;
    const random = () => ((seed = (Math.imul(1664525, seed) + 1013904223) >>> 0) / 4294967296);
    const colors = palettes[panel.dataset.profile] || palettes.balanced;
    const [space, haze, dusk, sun, light, umber] = colors;
    const x = width * (width < 440 ? .788 : .733);
    const y = height * .45;
    const radius = Math.min(width * .185, height * .355);
    const tau = Math.PI * 2;
    function disk(cx, cy, r, fill) {
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, tau);
      ctx.fillStyle = fill;
      ctx.fill();
    }
    function ramp(gradient, stops) {
      for (const [at, color] of stops) gradient.addColorStop(at, color);
      return gradient;
    }
    ctx.fillStyle = ramp(ctx.createLinearGradient(0, 0, 0, height), [
      [0, space], [.44, haze], [.76, dusk], [1, sun]
    ]);
    ctx.fillRect(0, 0, width, height);
    const glow = radius * 3.2;
    disk(x, y, glow, ramp(ctx.createRadialGradient(x, y, radius * .65, x, y, glow), [
      [0, sun], [.25, dusk + "99"], [1, dusk + "00"]
    ]));
    for (let i = 0; i < width * height / 300; i++) {
      disk(random() * width, random() * height * .78, random() ** 4 * .95 + .22,
        `rgba(255,246,221,${.22 + random() * .7})`);
    }
    ctx.save();
    ctx.translate(x, y);
    ctx.rotate(-.34);
    ctx.scale(radius, radius);
    const arc = (r, flatten, start, end, color, thickness) => {
      ctx.beginPath();
      ctx.ellipse(0, 0, r, r * flatten, 0, start, end);
      ctx.strokeStyle = color;
      ctx.lineWidth = thickness / radius;
      ctx.stroke();
    };
    arc(1.28, 1, 0, tau, light + "58", .65);
    arc(1.65, 1, 0, tau, light + "40", .65);
    arc(2.46, .185, 0, tau, light + "90", .9);
    disk(0, 0, 1, ramp(ctx.createLinearGradient(-.2, -1, .25, 1), [
      [0, light], [.27, sun], [.68, dusk], [1, umber]
    ]));
    ctx.save();
    ctx.clip();
    // Bands follow the curvature of the planet.
    for (let i = 0; i < 184; i++) {
      const h = random() * 2 - 1;
      ctx.beginPath();
      ctx.moveTo(-1, h);
      ctx.quadraticCurveTo(.12, h + .35 * (1 - h * h), 1, h);
      ctx.lineWidth = .002 + random() ** 5 * .035;
      ctx.strokeStyle = random() > .46 ? light + "28" : umber + "19";
      ctx.stroke();
    }
    ctx.restore();
    arc(1, 1, Math.PI * .96, tau, light + "bb", 1);
    for (const [r, stroke, color] of [[2.12, 1, light + "99"], [2.23, 4, light + "73"],
      [2.29, 1.2, light], [2.34, .6, sun], [2.46, .8, light]]) {
      arc(r, .185, 0, Math.PI, color, stroke);
    }
    disk(-1.11, -1.22, .132, light);
    disk(-1.124, -1.213, .13, space);
    disk(1.16, .54, .038, light);
    ctx.restore();

    // Fractal midpoints give each layer an independent rocky silhouette.
    function ridge(points, fill, trees) {
      const path = [];
      function segment(a, b, noise) {
        if (b[0] - a[0] <= 1.4) { path.push(a); return; }
        const mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2 + (random() - .5) * noise];
        segment(a, mid, noise * .62);
        segment(mid, b, noise * .62);
      }
      const peaks = points.map((p, i) => [width * i / (points.length - 1), height * p]);
      for (let i = 1; i < peaks.length; i++) segment(peaks[i - 1], peaks[i], height * .105);
      ctx.fillStyle = fill;
      ctx.beginPath();
      ctx.moveTo(0, height);
      for (const [px, py] of path) {
        ctx.lineTo(px, py);
        if (trees && random() < .72) {
          const h = height * (.012 + random() ** 3 * .075);
          ctx.lineTo(px + h * .12, py - h);
          ctx.lineTo(px + h * .25, py);
        }
      }
      ctx.lineTo(width, peaks.at(-1)[1]);
      ctx.lineTo(width, height);
      ctx.fill();
    }
    ridge([.83,.58,.68,.54,.65,.72,.61,.74,.78,.72,.63,.69,.57], haze + "74");
    ridge([.78,.68,.64,.76,.68,.75,.83,.79,.71,.63], space + "88");
    ridge([.6,.63,.74,.62,.72,.82,.87,.91,.82,.77,.66], space + "d6");
    ridge([.7,.75,.81,.72,.84,.9,.98,.91,.8], "#131519", true);
    ctx.fillStyle = ramp(ctx.createLinearGradient(0, 0, width, 0), [
      [0, "#14151af5"], [.24, "#18171bdb"], [.59, "#20181a19"], [1, "#15151b00"]
    ]);
    ctx.fillRect(0, 0, width, height);
    const image = ctx.getImageData(0, 0, canvas.width, canvas.height);
    for (let i = 0; i < image.data.length; i += 4) {
      const grain = (random() - .5) * 23;
      for (let channel = i; channel < i + 3; channel++) image.data[channel] += grain;
    }
    ctx.putImageData(image, 0, 0);
    canvas.dataset.rendered = key;
  }
  let pending;
  function redraw() {
    clearTimeout(pending);
    pending = setTimeout(draw, 70);
  }
  new ResizeObserver(redraw).observe(canvas);
  function updateProfile() {
    const value = profile.textContent.trim().toLowerCase();
    if (panel.dataset.profile === value) return;
    panel.dataset.profile = value;
    redraw();
  }
  updateProfile();
  new MutationObserver(updateProfile).observe(profile, {childList: true, characterData: true, subtree: true});
})();

// Studio displays the same rendered Home banner, including photo contrast.
(() => {
  const home = document.querySelector('.profile-panel');
  const studio = document.getElementById('bannerStudioPreview');
  if (!home || !studio) return;
  let pending = false, geometry = "";
  function sync() {
    pending = false;
    if (studio.querySelector('.is-dragging')) return;
    const copy = home.cloneNode(true);
    copy.classList.add('studio-home-copy');
    copy.querySelectorAll('[id]').forEach(e => { e.dataset.homeId = e.id; e.id = 'studio-' + e.id; });
    copy.querySelectorAll('[data-action]').forEach(e => e.removeAttribute('data-action'));
    copy.querySelectorAll('[data-banner-el]').forEach(e => e.remove());
    copy.querySelectorAll('[data-banner-custom]').forEach(e => {
      e.tabIndex = 0; e.setAttribute('role', 'button');
      e.setAttribute('aria-label', 'Edit ' + e.textContent);
      e.classList.toggle('is-selected', e.dataset.bannerCustom === document.getElementById('bannerTextTarget')?.value);
    });
    const source = home.querySelector('canvas');
    const canvas = copy.querySelector('canvas');
    if (source && canvas) { canvas.width = source.width; canvas.height = source.height; canvas.getContext('2d').drawImage(source, 0, 0); }
    copy.querySelectorAll('button').forEach(e => { e.tabIndex = -1; e.setAttribute('aria-disabled', 'true'); });
    studio.replaceChildren(copy);
    const panel = studio.getBoundingClientRect().width ? copy : home;
    const photo = panel.querySelector('.hero-banner')?.getBoundingClientRect();
    const profile = panel.querySelector('.profile-info')?.getBoundingClientRect();
    if (photo?.width && profile?.width) {
      const width = Math.max(44, photo.width - profile.width - 24);
      const value = width.toFixed(2) + 'px';
      if (document.documentElement.style.getPropertyValue('--banner-label-width') !== value) document.documentElement.style.setProperty('--banner-label-width', value);
      const signature = [photo.width, photo.height, profile.width, ...[...panel.querySelectorAll('[data-banner-custom]')].map(e => e.textContent + getComputedStyle(e.firstElementChild).font)].join('|');
      if (signature !== geometry) {
        geometry = signature;
        requestAnimationFrame(() => document.getElementById('bannerRevalidate')?.dispatchEvent(new Event('change', {bubbles:true})));
      }
    }
  }
  function schedule() { if (!pending) { pending = true; requestAnimationFrame(sync); } }
  new MutationObserver(schedule).observe(home, {subtree:true, childList:true, characterData:true, attributes:true});
  const resize = new ResizeObserver(schedule); resize.observe(home); resize.observe(studio);
  window.addEventListener("resize", schedule);
  document.addEventListener('pointerup', schedule);
  document.getElementById('bannerTextTarget')?.addEventListener('change', schedule);
  schedule();
})();

// Sample each label's actual cover-cropped photo region, independently of theme.
(() => {
  const device = document.querySelector('.device');
  let panel = document.querySelector('.profile-panel');
  let photo = panel?.querySelector('.banner-photo');
  if (!photo) return;
  let source = '', loaded = null, ticket = 0, timer;
  const targets = '.profile-kicker, #homeProfileValue, [data-home-id="homeProfileValue"], .banner-custom-label, .banner-el > :first-child';
  const luminance = (r,g,b) => {
    const c = [r,g,b].map(v => (v/=255) <= .04045 ? v/12.92 : ((v+.055)/1.055)**2.4);
    return c[0]*.2126+c[1]*.7152+c[2]*.0722;
  };
  async function update() {
    panel = [...document.querySelectorAll('.profile-panel')].find(e => e.getBoundingClientRect().width > 0) || panel;
    photo = panel.querySelector('.banner-photo');
    const current = ++ticket;
    const labels = [...panel.querySelectorAll(targets)];
    if (!device.classList.contains('has-banner-photo') || device.classList.contains('no-banner')) {
      labels.forEach(e => {e.classList.remove('photo-ink'); e.removeAttribute('data-photo-busy');});
      return;
    }
    const url = getComputedStyle(photo).backgroundImage.match(/^url\(["']?(.*?)["']?\)$/)?.[1];
    if (!url) return;
    try {
      if (url !== source) {
        source = url;
        const image = new Image();
        image.src = url;
        loaded = image.decode().then(() => image);
      }
      const image = await loaded;
      if (current !== ticket) return;
      const rect = photo.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      const canvas = document.createElement('canvas');
      canvas.width = Math.ceil(rect.width); canvas.height = Math.ceil(rect.height);
      const ctx = canvas.getContext('2d', {willReadFrequently:true});
      const scale = Math.max(rect.width/image.width, rect.height/image.height);
      const w = image.width*scale, h = image.height*scale;
      ctx.drawImage(image, (rect.width-w)/2, (rect.height-h)/2, w, h);
      ctx.fillStyle = getComputedStyle(photo.closest(".hero-banner"), "::before").backgroundColor; ctx.fillRect(0,0,canvas.width,canvas.height); for (const el of labels) {
        const r = el.getBoundingClientRect();
        if (!r.width || !r.height || r.left < rect.left || r.top < rect.top || r.right > rect.right || r.bottom > rect.bottom) {
          el.classList.remove('photo-ink'); el.removeAttribute('data-photo-busy'); continue;
        }
        const x = Math.max(0, Math.floor(r.left-rect.left)), y = Math.max(0, Math.floor(r.top-rect.top));
        const sw = Math.min(canvas.width-x,Math.ceil(r.width)), sh = Math.min(canvas.height-y,Math.ceil(r.height));
        if (sw<=0 || sh<=0) continue;
        const pixels = ctx.getImageData(x,y,sw,sh).data;
        let low=1, high=0, sum=0, count=0;
        for(let i=0;i<pixels.length;i+=16) {
          const l=luminance(pixels[i],pixels[i+1],pixels[i+2]);
          low=Math.min(low,l);high=Math.max(high,l);sum+=l;count++;
        }
        const dark = sum/count > .19;
        el.style.setProperty('--photo-ink',dark?'#111':'#fff');
        el.style.setProperty('--photo-guard',dark?'255 255 255':'0 0 0');
        el.dataset.photoBusy = String(high-low > .18 || (dark ? (low+.05)/.0556 : 1.05/(high+.05)) < 4.5);
        el.classList.add('photo-ink');
      }
    } catch {
      // An unreadable external image still receives deterministic local protection.
      labels.forEach(el=>{el.style.setProperty('--photo-ink','#fff');el.style.setProperty('--photo-guard','0 0 0');el.dataset.photoBusy='true';el.classList.add('photo-ink');});
    }
  }
  function schedule(){clearTimeout(timer);timer=setTimeout(update,90);}
  new ResizeObserver(schedule).observe(panel);
  new MutationObserver(schedule).observe(photo,{attributes:true});
  new MutationObserver(schedule).observe(device,{attributes:true,attributeFilter:['class','data-theme','style']});
  new MutationObserver(records => {
    if (records.some(r => r.type !== 'attributes' || r.target.matches('[data-banner-el], [data-banner-custom]'))) schedule();
  }).observe(panel,{childList:true,subtree:true,characterData:true,attributes:true,attributeFilter:['style','class']});
  const studio = document.getElementById('bannerStudioPreview');
  if (studio) new MutationObserver(records => { if (records.some(r => r.type === 'childList' || r.target.matches('[data-banner-custom]'))) schedule(); }).observe(studio,{childList:true,subtree:true,attributes:true,attributeFilter:['style']});
  window.addEventListener('resize',schedule); document.addEventListener('input',schedule);
  schedule();
})();

// Personalization uses current Home content and the application's navigation.
(() => {
 const preview=document.getElementById('previewPhone'),home=document.getElementById('screen-home'),nav=document.getElementById('tabbar'),device=document.getElementById('device');
 if(!preview||!home||!nav)return;
 let pending=false;
 function render(){pending=false;const banner=home.querySelector('.profile-panel')?.cloneNode(true),card=home.querySelector('.quick-list .row')?.cloneNode(true),tabs=nav.cloneNode(true);if(!banner)return;
 const wrap=document.createElement('div');wrap.className='theme-home-content';wrap.append(banner);
 if(card){const list=document.createElement('div');list.className='quick-list';list.append(card);wrap.append(list)}
 tabs.classList.remove('is-detail-hidden');
 tabs.querySelectorAll('[data-tab]').forEach(e=>e.classList.toggle('is-active',e.dataset.tab==='home'));
 wrap.append(tabs);
 wrap.querySelectorAll('[id]').forEach(e=>{e.dataset.homeId=e.id;e.removeAttribute('id')});
 wrap.querySelectorAll('[data-action],[data-nav],[data-back],[data-tab]').forEach(e=>{e.removeAttribute('data-action');e.removeAttribute('data-nav');e.removeAttribute('data-back');e.removeAttribute('data-tab')});
 wrap.querySelectorAll('button,a,[tabindex]').forEach(e=>e.tabIndex=-1);
 const source=home.querySelector('canvas'),canvas=wrap.querySelector('canvas');if(source&&canvas){canvas.width=source.width;canvas.height=source.height;canvas.getContext('2d').drawImage(source,0,0)}
 preview.replaceChildren(wrap);
 }
 function schedule(){if(!pending){pending=true;requestAnimationFrame(render)}}
 new MutationObserver(schedule).observe(home,{subtree:true,childList:true,characterData:true,attributes:true});
 new MutationObserver(schedule).observe(device,{attributes:true});new MutationObserver(schedule).observe(nav,{subtree:true,attributes:true,childList:true});schedule();
})();

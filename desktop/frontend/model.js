'use strict';

const modelPhotos = new Map([
  ['sm-a207f', {asset:'models/galaxy-a20s.jpg', credit:'Samsung', code:'SM-A207F'}],
  ['a202sh', {asset:'models/aquos-r7.png', credit:'Sharp', code:'A202SH'}],
]);

function modelIdentity(model) {
  const key = (model || '').trim().toLowerCase().replace(/[ _-]+/g, '-');
  const record = modelNames.get(key);
  if (!record) return null;
  const [brand, name] = record;
  return {label: name.toLowerCase().startsWith(brand.toLowerCase()) ? name : [brand, name].filter(Boolean).join(' '),
    photo:modelPhotos.get(key)};
}

// Windows WPD may supply only a friendly name when USB debugging is off.
function friendlyIdentity(name) {
  const label = (name || '').trim().replace(/_/g, ' ').toLowerCase();
  const aliases = [
    ['sm-a207f', /(?:^|[^a-z0-9])(?:sm[- ]a207f|(?:samsung )?galaxy a20s)(?=$|[^a-z0-9])/],
    ['a202sh', /(?:^|[^a-z0-9])(?:a202sh|(?:sharp )?aquos r7)(?=$|[^a-z0-9])/],
  ];
  const match = aliases.find(([, pattern]) => pattern.test(label));
  return match && modelIdentity(match[0]);
}

function presentPhone(phone) {
  if (!phone.transport.startsWith('android') && phone.transport !== 'mtp') return phone;
  const identity = modelIdentity(phone.model) || friendlyIdentity(phone.model || phone.name);
  return identity ? {...phone, name:identity.label, photo:identity.photo} : phone;
}

function productArt(phone) {
  const fallback = () => menuIcon(phone.transport === 'ios' ? 'ios' : 'phone');
  if (!phone.photo) return fallback();
  const img = document.createElement('img');
  img.addEventListener('error', () => img.replaceWith(fallback()), {once:true});
  img.src = new URL(phone.photo.asset, document.baseURI).href;
  img.className = 'product-photo';
  img.alt = phone.name + ' product image';
  return img;
}

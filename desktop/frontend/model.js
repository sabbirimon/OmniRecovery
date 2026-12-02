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

function presentPhone(phone) {
  if (!phone.transport.startsWith('android')) return phone;
  const identity = modelIdentity(phone.model);
  return identity ? {...phone, name:identity.label, photo:identity.photo} : phone;
}

function productArt(phone) {
  if (!phone.photo) return menuIcon('phone');
  const img = document.createElement('img');
  img.src = phone.photo.asset;
  img.className = 'product-photo';
  img.alt = phone.name + ' product image';
  return img;
}

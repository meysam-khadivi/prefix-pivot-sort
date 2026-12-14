// Partial McIlroy adversary: a fraction f of the elements gets fixed random small values first
// (so run scans / sortedness checks see disorder), the rest is "gas" that the adversary freezes
// lazily, always making the quick sort's pivot as bad as possible.
// Build: g++ -O2 -std=c++17 partial_adversary.cpp -o partial_adversary
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <functional>
#include <type_traits>
#include <vector>
#include "../cpp/prefix_pivot_sort.hpp"
#include "../benchmark/cpp/pdqsort.h"
#include <cstdio>
#include <cmath>
#include <vector>
#include <random>
#include <algorithm>
static std::vector<long> val; static long gas, nsolid, candidate; static long long ncmp;
struct Adv{ bool operator()(int x,int y)const{ ncmp++;
  if(val[x]==gas && val[y]==gas){ if(x==candidate) val[x]=nsolid++; else val[y]=nsolid++; }
  if(val[x]==gas) candidate=x; else if(val[y]==gas) candidate=y;
  return val[x]<val[y]; } };
template<class F> double run(long n,double f,int mode,F sortf){
  std::mt19937_64 r(n*7+(long)(f*1000)+mode);
  val.assign(n,0); gas=4*n+10; candidate=0; ncmp=0;
  long nfix=0;
  for(long i=0;i<n;i++){ bool fix = (r()%1000000) < f*1000000;
    if(fix){ nfix++; val[i]= mode==0 ? (long)(r()%n) : (mode==1 ? i : n-i); } else val[i]=gas; }
  nsolid=n+1;                       // lazily frozen values are larger than the fixed ones
  std::vector<int> a(n); for(long i=0;i<n;i++)a[i]=i;
  sortf(a.data(),n,Adv());
  for(long i=1;i<n;i++) if(val[a[i]]<val[a[i-1]]){ printf("  NOT SORTED!\n"); break; }
  return (double)ncmp/(n*std::log2((double)n));
}
int main(){
  const char*mn[]={"random fixed","ascending fixed","descending fixed"};
  for(int mode=0;mode<3;mode++){
  printf("partial adversary (%s values): comparisons / (n log2 n)\n%9s %6s %10s %10s %10s\n",mn[mode],"n","f","Prefix Pivot Sort","pdqsort","std::sort");
  for(long n:{10000L,100000L,1000000L}) for(double f:{0.0,0.001,0.01,0.1,0.3,0.5,0.7,0.9,0.99}){
    double a5=run(n,f,mode,[](int*a,long n,Adv c){prefix_pivot::sort(a,a+n,c);});
    double pq=run(n,f,mode,[](int*a,long n,Adv c){pdqsort(a,a+n,c);});
    double ss=run(n,f,mode,[](int*a,long n,Adv c){std::sort(a,a+n,c);});
    printf("%9ld %6.3f %10.2f %10.2f %10.2f\n",n,f,a5,pq,ss);
  }}
}
